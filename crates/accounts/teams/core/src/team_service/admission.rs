//! Admitting a member to a team. Every way of joining (an accepted invite,
//! domain auto-join, the invite link, an agent teammate) takes the team
//! billing guard, writes the membership row and runs
//! [`TeamServiceImpl::admit_member`], which keeps the guard until the seat is
//! billed and its roles granted. So a join and the team starting to pay
//! (which bills every member) never both bill the same member, and a member
//! never joins a paying team unbilled. The slow steps after that (ending a
//! personal plan at Stripe, joining channels) run without the guard, so its
//! small connection pool is free until the final confirmation write.
//!
//! A team is entirely free or entirely paid, and nobody on a team pays for a
//! plan of their own: a paying team bills the new member's seat, and the
//! member's personal plan ends, refunded for its unused time.

use macro_event_broker_core::MacroEventBroker;
use macro_user_id::user_id::MacroUserIdStr;
use notification_core::{service::NotificationIngress, trace_context};
use roles_and_permissions_core::{
    model::{RoleId, UserRolesAndPermissionsError},
    port::UserRolesAndPermissionsService,
};

use std::collections::HashSet;

use super::{
    SeatBilling, TeamServiceImpl, channel_error_to_team_error, team_member_roles_to_add,
    team_member_roles_to_remove,
};
use crate::{
    contacts_enqueuer::ContactsEnqueuer,
    crm_enqueuer::CrmEnqueuer,
    customer_repo::CustomerRepository,
    events::TeamJoinMethod,
    join_notification::{TeamJoinNotification, TeamMemberJoinMethod},
    model::{
        AcceptedTeamInvite, CustomerError, JoinTeamError, SeatPlan, TeamError, TeamMember, TeamRole,
    },
    open_seat_release::OpenSeatRelease,
    owned_entity_cleanup::OwnedEntityCleanup,
    team_analytics::TeamAnalytics,
    team_channels::TeamChannels,
    team_crm_settings_repo::TeamCrmSettingsRepository,
    team_repo::TeamRepository,
};

/// How the membership row was written, so a failed admission removes it the
/// same way.
pub(super) enum Membership<'a> {
    /// An accepted invite: undoing it restores the invite.
    Invite(&'a AcceptedTeamInvite<'a>),
    /// A direct add (domain auto-join, invite link, agent teammate).
    Direct(uuid::Uuid),
}

impl Membership<'_> {
    fn id(&self) -> uuid::Uuid {
        match self {
            Self::Invite(accepted) => accepted.admission_id,
            Self::Direct(id) => *id,
        }
    }
}

/// What a new member's seat costs the team.
#[derive(Debug, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum JoiningSeat<Provider: stripe_provider::StripeTypes> {
    /// A free team: no seat and no paid roles.
    Free,
    /// An enterprise team, or an included seat on a paying team: paid roles
    /// with no seat billed.
    Covered,
    /// A seat billed on the team subscription. `linked` when the join linked
    /// the owner's subscription, so the whole team has just started paying.
    Billed {
        subscription: Provider::SubscriptionId,
        linked: bool,
    },
}

/// What an admission has done so far, undone in reverse when a later step
/// fails.
struct Undo<'a, Provider: stripe_provider::StripeTypes> {
    membership: Membership<'a>,
    seat_billing: SeatBilling,
    /// The roles the member held before joining: undoing never removes them.
    roles_before: HashSet<RoleId>,
    /// The seat the join billed.
    seat: Option<(Provider::SubscriptionId, SeatPlan)>,
    /// Only the roles the admission added: a role the member already held
    /// (from a personal plan) stays when the join is undone.
    roles: Vec<RoleId>,
    /// The guard was released: the team may have started paying since, and
    /// billed this member and stamped their roles with everyone else's.
    released: bool,
    /// The member was added to the team's channels.
    channels: bool,
    /// The join linked the owner's subscription: the team started paying.
    linked: bool,
    /// The outbox write began, so rollback must disarm it even if its reply was lost.
    notification_id: Option<uuid::Uuid>,
}

impl<'a, Provider: stripe_provider::StripeTypes> Undo<'a, Provider> {
    fn new(
        membership: Membership<'a>,
        seat_billing: SeatBilling,
        roles_before: HashSet<RoleId>,
    ) -> Self {
        Self {
            membership,
            seat_billing,
            roles_before,
            seat: None,
            roles: Vec::new(),
            released: false,
            channels: false,
            linked: false,
            notification_id: None,
        }
    }
}

impl<Provider: stripe_provider::StripeTypes, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
    TeamServiceImpl<Provider, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
where
    TR: TeamRepository<Provider>,
    CR: CustomerRepository<Provider>,
    CS: TeamChannels,
    URPS: UserRolesAndPermissionsService,
    NI: NotificationIngress,
    CE: CrmEnqueuer,
    TCRMS: TeamCrmSettingsRepository,
    TA: TeamAnalytics,
    CNE: ContactsEnqueuer,
    EB: MacroEventBroker,
    OSR: OpenSeatRelease,
    OEC: OwnedEntityCleanup,
{
    /// Bills, entitles and seats a member whose membership row was just
    /// written: bills their seat on a paying team, grants a paying or
    /// enterprise team's roles, adds them to the team's channels, then ends
    /// their personal plan. If a step fails, everything before it is undone,
    /// the membership included. Ending the personal plan cannot be undone,
    /// so it runs last.
    ///
    /// `billing` is the team billing guard the caller took before writing
    /// the membership row. It is released once the seat is billed and its
    /// roles granted, and taken again to undo a failed join.
    #[tracing::instrument(
        name = "team.admit_member",
        skip_all,
        fields(
            team_id = %member.team_id,
            seat = tracing::field::Empty,
            plan = tracing::field::Empty,
        ),
        err
    )]
    pub(super) async fn admit_member(
        &self,
        member: &mut TeamMember<'static>,
        membership: Membership<'_>,
        seat_billing: SeatBilling,
        billing: CR::TeamBillingGuard,
        join_method: &TeamJoinMethod,
    ) -> Result<(), JoinTeamError> {
        let roles_before = match self
            .user_roles_and_permissions_service
            .get_user_roles(&member.user_id)
            .await
        {
            Ok(roles) => roles,
            Err(error) => {
                self.undo_admission(member, Undo::new(membership, seat_billing, HashSet::new()))
                    .await;
                return Err(error.into());
            }
        };
        let mut undo = Undo::new(membership, seat_billing, roles_before);
        let mut billing = Some(billing);
        let admitted = self
            .admit_member_steps(member, &mut undo, &mut billing, join_method)
            .await;
        let linked = undo.linked;
        if let Err(error) = &admitted {
            tracing::warn!(error = ?error, "admitting a team member failed; undoing the join");
            if let Some(notification_id) = undo.notification_id
                && let Err(error) = self
                    .team_repository
                    .abandon_member_join(notification_id)
                    .await
            {
                tracing::error!(?error, %notification_id, "could not abandon a failed team join notification");
            }
            // A removal and a new admission can both finish while the guard
            // is released. Never undo the replacement's seat, roles or access.
            if let Some(_guard) = billing.take() {
                self.undo_admission(member, undo).await;
            } else if let Some(_guard) = self.relock_admission(member.team_id).await {
                let id = undo.membership.id();
                match self
                    .team_repository
                    .is_pending_admission(member.team_id, &member.user_id, id)
                    .await
                {
                    Ok(true) => self.undo_admission(member, undo).await,
                    Ok(false) => tracing::info!(%id, "skipping rollback of a superseded admission"),
                    Err(error) => {
                        tracing::error!(?error, %id, "could not verify admission before rollback")
                    }
                }
            }
        }
        // Linking the owner's subscription billed everyone already on the
        // team, and stays even when this join fails: their own plans end.
        // Failing that is theirs, not this join's, so it is logged.
        if linked {
            self.end_members_personal_plans::<JoinTeamError>(
                &member.team_id,
                Some(&member.user_id),
            )
            .await
            .inspect_err(|error| {
                tracing::error!(
                    error = ?error,
                    "ending the personal plans of a newly paying team's members failed"
                );
            })
            .ok();
        }
        admitted
    }

    async fn admit_member_steps(
        &self,
        member: &mut TeamMember<'static>,
        undo: &mut Undo<'_, Provider>,
        billing: &mut Option<CR::TeamBillingGuard>,
        join_method: &TeamJoinMethod,
    ) -> Result<(), JoinTeamError> {
        let span = tracing::Span::current();
        let seat = self.joining_seat(member, undo.seat_billing).await?;
        undo.linked = matches!(seat, JoiningSeat::Billed { linked: true, .. });
        span.record("seat", seat.as_ref());
        span.record("plan", tracing::field::display(member.plan));

        if let JoiningSeat::Billed { subscription, .. } = &seat {
            self.customer_repository
                .increment_seat_count(subscription, member.plan, 1)
                .await?;
            undo.seat = Some((subscription.clone(), member.plan));
        }

        if !matches!(seat, JoiningSeat::Free) {
            undo.roles = self.add_seat_roles(member, &undo.roles_before).await?;
        }
        // The seat is billed: the rest needs no guard.
        drop(billing.take());
        undo.released = true;

        self.channel_service
            .join_team_channels(&member.team_id, &member.user_id)
            .await
            .map_err(|error| JoinTeamError::TeamError(channel_error_to_team_error(error)))?;
        undo.channels = true;

        let customer = self
            .team_repository
            .get_stripe_customer_id(&member.user_id)
            .await?;
        let id = undo.membership.id();
        let method = match join_method {
            TeamJoinMethod::InviteAccepted { .. } => TeamMemberJoinMethod::InviteAccepted,
            TeamJoinMethod::DomainAutoJoin => TeamMemberJoinMethod::DomainAutoJoin,
            TeamJoinMethod::InviteLink => TeamMemberJoinMethod::InviteLink,
            TeamJoinMethod::TeamAgent { .. } => TeamMemberJoinMethod::TeamAgent,
        };
        // Staging always holds delivery. Even a lost database reply here is
        // safe to compensate, because only a later confirmation can send.
        undo.notification_id = Some(id);
        self.team_repository
            .record_member_join(&TeamJoinNotification {
                id,
                team_id: member.team_id,
                member_id: member.user_id.clone(),
                method,
                confirmed: false,
                traceparent: trace_context::current().remove("traceparent"),
            })
            .await?;
        if let Some(customer) = customer {
            self.end_personal_plan(&customer).await?;
        }
        // Removal holds this guard through compensation. Never confirm while
        // the membership might be temporarily absent. The personal plan may
        // already have ended, so retry the same admission without undoing it.
        let Some(_guard) = self.relock_admission(member.team_id).await else {
            tracing::error!(notification_id = %id, "leaving team admission pending");
            return Ok(());
        };
        if self.team_repository.confirm_member_join(id).await.is_err()
            && let Err(error) = self.team_repository.confirm_member_join(id).await
        {
            tracing::error!(?error, notification_id = %id, "team admission confirmation remains unresolved");
        }
        Ok(())
    }

    async fn relock_admission(&self, team_id: uuid::Uuid) -> Option<CR::TeamBillingGuard> {
        for attempt in 1..=2 {
            match self.customer_repository.lock_team_billing(&team_id).await {
                Ok(guard) => return Some(guard),
                Err(error) => {
                    tracing::warn!(?error, %team_id, attempt, "could not reacquire the admission guard")
                }
            }
        }
        tracing::error!(%team_id, "team admission needs reconciliation");
        None
    }

    /// Decides what the new member's seat costs, billing it on a paying
    /// team's subscription at the plan new members get. A team whose owner
    /// subscribed before teams billed per seat links that subscription first
    /// (`link_owner_subscription_locked`), which bills every other member.
    async fn joining_seat(
        &self,
        member: &mut TeamMember<'static>,
        seat_billing: SeatBilling,
    ) -> Result<JoiningSeat<Provider>, JoinTeamError> {
        let team_id = member.team_id;
        if self
            .team_repository
            .get_team_enterprise_status(&team_id)
            .await?
        {
            return Ok(JoiningSeat::Covered);
        }
        let paying = self
            .team_repository
            .get_team_payment_status(&team_id)
            .await?;
        let subscription = self
            .team_repository
            .get_team_subscription_id(&team_id)
            .await?;

        // An included seat only reads whether the team pays: it never
        // touches the subscription.
        if seat_billing == SeatBilling::Included {
            return Ok(if paying && subscription.is_some() {
                JoiningSeat::Covered
            } else {
                JoiningSeat::Free
            });
        }

        let (subscription, linked) = match (paying, subscription) {
            (true, Some(subscription)) => (subscription, false),
            (true, None) => return Ok(JoiningSeat::Free),
            // A team whose subscription lapsed takes no members until it pays.
            (false, Some(_)) => return Err(TeamError::TeamNotPaying.into()),
            (false, None) => match self
                .link_owner_subscription_locked(&team_id, Some(&member.user_id))
                .await
                .map_err(|error| error.into_join_team_error())?
            {
                Some(subscription) => (subscription, true),
                None => return Ok(JoiningSeat::Free),
            },
        };
        member.plan = self
            .joining_seat_plan(&team_id, &member.user_id, &subscription, member.plan)
            .await?;
        Ok(JoiningSeat::Billed {
            subscription,
            linked,
        })
    }

    /// Adds the team seat's roles and returns the ones the member did not
    /// already hold, so undoing the join removes only those.
    async fn add_seat_roles(
        &self,
        member: &TeamMember<'_>,
        held: &HashSet<RoleId>,
    ) -> Result<Vec<RoleId>, UserRolesAndPermissionsError> {
        let added: Vec<RoleId> = team_member_roles_to_add(member.plan)
            .into_iter()
            .filter(|role| !held.contains(role))
            .collect();
        if let Ok(roles) = non_empty::NonEmpty::new(added.as_slice()) {
            self.user_roles_and_permissions_service
                .dangerous_upsert_roles_for_user(&member.user_id, roles)
                .await?;
        }
        Ok(added)
    }

    /// Ends every plan the member pays for on their own. They join a free
    /// team on the free plan, and a paying team pays for their seat.
    async fn end_personal_plan(
        &self,
        customer_id: &Provider::CustomerId,
    ) -> Result<(), JoinTeamError> {
        let ended = self
            .customer_repository
            .end_personal_subscriptions(customer_id)
            .await?;
        if !ended.is_empty() {
            tracing::info!(
                ended = ended.len(),
                "ended the new team member's personal plan"
            );
        }
        Ok(())
    }

    /// Ends the personal plans of every billable member of a team that has
    /// just started paying, except its owner and `except`: the team now pays for their
    /// seats. Run without the team billing guard; each member is one Stripe
    /// listing, plus the cancellation of any plan they pay for.
    pub(super) async fn end_members_personal_plans<E>(
        &self,
        team_id: &uuid::Uuid,
        except: Option<&MacroUserIdStr<'_>>,
    ) -> Result<(), E>
    where
        E: From<TeamError> + From<CustomerError>,
    {
        let members = self
            .team_repository
            .get_billable_team_members(team_id)
            .await?;
        // The owner's subscription is the team's: never theirs to end here.
        for member in members.iter().filter(|member| {
            member.role != TeamRole::Owner
                && except.is_none_or(|user| member.user_id.as_ref() != user.as_ref())
        }) {
            if let Some(customer_id) = self
                .team_repository
                .get_stripe_customer_id(&member.user_id)
                .await?
            {
                self.customer_repository
                    .end_personal_subscriptions(&customer_id)
                    .await?;
            }
        }
        Ok(())
    }

    /// The seat a failed join takes back, read under the guard: the team's
    /// subscription and the member's plan as they are now, when the join
    /// billed a seat or the team may have started paying (and billed every
    /// member) after the guard was released. Falls back to the seat the join
    /// billed when the team no longer reads as paying.
    async fn seat_to_release(
        &self,
        member: &TeamMember<'_>,
        undo: &Undo<'_, Provider>,
    ) -> Option<(Provider::SubscriptionId, SeatPlan)> {
        if undo.seat_billing == SeatBilling::Included || (undo.seat.is_none() && !undo.released) {
            return None;
        }
        let now = self
            .billed_subscription(&member.team_id)
            .await
            .inspect_err(|error| {
                tracing::error!(error = ?error, "unable to read the team's billing to undo a join");
            })
            .ok()
            .flatten();
        let Some(subscription) = now else {
            return undo.seat.clone();
        };
        let plan = self
            .team_repository
            .get_team_member(&member.team_id, &member.user_id)
            .await
            .map(|current| current.plan)
            .unwrap_or(member.plan);
        Some((subscription, plan))
    }

    /// The subscription a team bills its members' seats on: `None` for an
    /// enterprise or free team.
    async fn billed_subscription(
        &self,
        team_id: &uuid::Uuid,
    ) -> Result<Option<Provider::SubscriptionId>, TeamError> {
        if self
            .team_repository
            .get_team_enterprise_status(team_id)
            .await?
        {
            return Ok(None);
        }
        if !self
            .team_repository
            .get_team_payment_status(team_id)
            .await?
        {
            return Ok(None);
        }
        self.team_repository.get_team_subscription_id(team_id).await
    }

    /// Best-effort undo of an admission, in reverse order. Failures are
    /// logged; the join itself has already failed.
    async fn undo_admission(&self, member: &TeamMember<'_>, undo: Undo<'_, Provider>) {
        if undo.channels {
            self.channel_service
                .leave_team_channels(&member.team_id, &member.user_id)
                .await
                .inspect_err(|error| {
                    tracing::error!(error = ?error, "unable to leave the channels of a failed team join");
                })
                .ok();
        }
        let seat = self.seat_to_release(member, &undo).await;
        // Once the guard was released, the team may have started paying and
        // stamped this member like everyone else: take back every team role
        // they did not hold before joining, not just the ones the join added.
        let roles: Vec<RoleId> = if undo.released {
            team_member_roles_to_remove()
                .into_iter()
                .filter(|role| !undo.roles_before.contains(role))
                .collect()
        } else {
            undo.roles
        };
        if let Ok(roles) = non_empty::NonEmpty::new(roles.as_slice()) {
            self.user_roles_and_permissions_service
                .dangerous_remove_roles_from_user(&member.user_id, &roles)
                .await
                .inspect_err(|error| {
                    tracing::error!(error = ?error, "unable to remove the roles of a failed team join");
                })
                .ok();
        }
        if let Some((subscription_id, plan)) = seat {
            self.customer_repository
                .decrement_seat_count(&subscription_id, plan, 1)
                .await
                .inspect_err(|error| {
                    tracing::error!(error = ?error, "unable to remove the seat of a failed team join");
                })
                .ok();
        }
        let removed = match undo.membership {
            Membership::Invite(accepted) => self
                .team_repository
                .rollback_accept_team_invite(accepted)
                .await
                .map_err(|error| format!("{error:?}")),
            Membership::Direct(_) => self
                .team_repository
                .remove_user_from_team(&member.team_id, &member.user_id)
                .await
                .map(|_| ())
                .map_err(|error| format!("{error:?}")),
        };
        if let Err(error) = removed {
            tracing::error!(
                error,
                "unable to remove the membership of a failed team join"
            );
        }
    }
}

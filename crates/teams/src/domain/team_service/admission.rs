//! Admitting a member to a team. Every way of joining (an accepted invite,
//! domain auto-join, the invite link, an agent teammate) takes the team
//! billing guard, writes the membership row and runs
//! [`TeamServiceImpl::admit_member`], which keeps the guard until the seat is
//! billed and its roles granted. So a join and the team starting to pay
//! (which bills every member) never both bill the same member, and a member
//! never joins a paying team unbilled. The slow steps after that (ending a
//! personal plan at Stripe, joining channels) run without the guard, so its
//! small connection pool is held only for the seat itself.
//!
//! A team is entirely free or entirely paid, and nobody on a team pays for a
//! plan of their own: a paying team bills the new member's seat, and the
//! member's personal plan ends, refunded for its unused time.

use channels::domain::ports::ChannelService;
use macro_event_broker::MacroEventBroker;
use macro_user_id::user_id::MacroUserIdStr;
use notification::domain::service::NotificationIngress;
use roles_and_permissions::domain::{
    model::{RoleId, UserRolesAndPermissionsError},
    port::UserRolesAndPermissionsService,
};

use super::{SeatBilling, TeamServiceImpl, channel_error_to_team_error, team_member_roles_to_add};
use crate::domain::{
    contacts_enqueuer::ContactsEnqueuer,
    crm_enqueuer::CrmEnqueuer,
    customer_repo::CustomerRepository,
    model::{
        AcceptedTeamInvite, CustomerError, JoinTeamError, SeatPlan, TeamError, TeamMember, TeamRole,
    },
    open_seat_release::OpenSeatRelease,
    owned_entity_cleanup::OwnedEntityCleanup,
    team_analytics::TeamAnalytics,
    team_crm_settings_repo::TeamCrmSettingsRepository,
    team_repo::TeamRepository,
};

/// How the membership row was written, so a failed admission removes it the
/// same way.
pub(super) enum Membership<'a> {
    /// An accepted invite: undoing it restores the invite.
    Invite(&'a AcceptedTeamInvite<'a>),
    /// A direct add (domain auto-join, invite link, agent teammate).
    Direct,
}

/// What a new member's seat costs the team.
#[derive(Debug, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum JoiningSeat {
    /// A free team: no seat and no paid roles.
    Free,
    /// An enterprise team, or an included seat on a paying team: paid roles
    /// with no seat billed.
    Covered,
    /// A seat billed on the team subscription. `linked` when the join linked
    /// the owner's subscription, so the whole team has just started paying.
    Billed {
        subscription: stripe::SubscriptionId,
        linked: bool,
    },
}

/// What an admission has done so far, undone in reverse when a later step
/// fails.
struct Undo<'a> {
    membership: Membership<'a>,
    seat: Option<(stripe::SubscriptionId, SeatPlan)>,
    /// Only the roles the admission added: a role the member already held
    /// (from a personal plan) stays when the join is undone.
    roles: Vec<RoleId>,
    /// The member was added to the team's channels.
    channels: bool,
}

impl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
    TeamServiceImpl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
where
    TR: TeamRepository,
    CR: CustomerRepository,
    CS: ChannelService + Clone,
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
    ) -> Result<(), JoinTeamError> {
        let mut undo = Undo {
            membership,
            seat: None,
            roles: Vec::new(),
            channels: false,
        };
        let mut billing = Some(billing);
        let admitted = self
            .admit_member_steps(member, seat_billing, &mut undo, &mut billing)
            .await;
        if let Err(error) = &admitted {
            tracing::warn!(error = ?error, "admitting a team member failed; undoing the join");
            // Undo under the guard too, so a team starting to pay never
            // counts a member whose seat the undo is taking back.
            let _billing = match billing.take() {
                Some(guard) => Some(guard),
                None => self
                    .customer_repository
                    .lock_team_billing(&member.team_id)
                    .await
                    .inspect_err(|error| {
                        tracing::error!(error = ?error, "undoing a failed team join without the billing guard");
                    })
                    .ok(),
            };
            self.undo_admission(member, undo).await;
        }
        admitted
    }

    async fn admit_member_steps(
        &self,
        member: &mut TeamMember<'static>,
        seat_billing: SeatBilling,
        undo: &mut Undo<'_>,
        billing: &mut Option<CR::TeamBillingGuard>,
    ) -> Result<(), JoinTeamError> {
        let span = tracing::Span::current();
        let seat = self.joining_seat(member, seat_billing).await?;
        span.record("seat", seat.as_ref());
        span.record("plan", tracing::field::display(member.plan));

        if let JoiningSeat::Billed { subscription, .. } = &seat {
            self.customer_repository
                .increment_seat_count(subscription, member.plan, 1)
                .await?;
            undo.seat = Some((subscription.clone(), member.plan));
        }

        if !matches!(seat, JoiningSeat::Free) {
            undo.roles = self.add_seat_roles(member).await?;
        }
        // The seat is billed: the rest needs no guard.
        drop(billing.take());

        self.channel_service
            .auto_join_by_team_id(&member.team_id, &member.user_id)
            .await
            .map_err(|error| JoinTeamError::TeamError(channel_error_to_team_error(error)))?;
        undo.channels = true;

        // Last, since it cannot be undone. The personal plan's own
        // cancellation revokes the roles it granted, and the team seat's
        // roles are stamped again after that revoke
        // (`TeamService::restore_member_seat_roles`).
        self.end_personal_plan(&member.user_id).await?;

        // Linking the owner's subscription billed everyone already on the
        // team: their own plans end too. Failing that is theirs, not this
        // join's, so it is logged rather than undoing the join.
        if matches!(seat, JoiningSeat::Billed { linked: true, .. }) {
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
        Ok(())
    }

    /// Decides what the new member's seat costs, billing it on a paying
    /// team's subscription at the plan new members get. A team whose owner
    /// subscribed before teams billed per seat links that subscription first
    /// (`link_owner_subscription_locked`), which bills every other member.
    async fn joining_seat(
        &self,
        member: &mut TeamMember<'static>,
        seat_billing: SeatBilling,
    ) -> Result<JoiningSeat, JoinTeamError> {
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
    ) -> Result<Vec<RoleId>, UserRolesAndPermissionsError> {
        let held = self
            .user_roles_and_permissions_service
            .get_user_roles(&member.user_id)
            .await?;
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
    async fn end_personal_plan(&self, user_id: &MacroUserIdStr<'_>) -> Result<(), JoinTeamError> {
        let Some(customer_id) = self.team_repository.get_stripe_customer_id(user_id).await? else {
            return Ok(());
        };
        let ended = self
            .customer_repository
            .end_personal_subscriptions(&customer_id)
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

    /// Best-effort undo of an admission, in reverse order. Failures are
    /// logged; the join itself has already failed.
    async fn undo_admission(&self, member: &TeamMember<'_>, undo: Undo<'_>) {
        if undo.channels {
            self.channel_service
                .leave_by_team_id(&member.team_id, &member.user_id)
                .await
                .inspect_err(|error| {
                    tracing::error!(error = ?error, "unable to leave the channels of a failed team join");
                })
                .ok();
        }
        if let Ok(roles) = non_empty::NonEmpty::new(undo.roles.as_slice()) {
            self.user_roles_and_permissions_service
                .dangerous_remove_roles_from_user(&member.user_id, &roles)
                .await
                .inspect_err(|error| {
                    tracing::error!(error = ?error, "unable to remove the roles of a failed team join");
                })
                .ok();
        }
        if let Some((subscription_id, plan)) = undo.seat {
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
            Membership::Direct => self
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

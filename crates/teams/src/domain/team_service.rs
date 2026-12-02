//! Contains the service logic for teams

mod invite_link;
#[cfg(feature = "ports")]
pub mod invite_reminders;
mod subscription_items;
#[cfg(test)]
mod test;

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use channels::domain::{
    models::{ChannelType, CreateChannelRequest, Sender},
    ports::{ChannelMutationErr, ChannelService},
};
use entity_access::domain::models::{
    AdminTeamRole, EntityAccessReceipt, MemberTeamRole, OwnerTeamRole,
};
use macro_event_broker::{MacroEventBroker, NoopMacroEventBroker};
use macro_user_id::{
    cowlike::CowLike,
    email::{Email, ReadEmailParts},
    lowercased::Lowercase,
    user_id::MacroUserIdStr,
};
use roles_and_permissions::domain::{
    model::{RoleId, UserRolesAndPermissionsError},
    port::UserRolesAndPermissionsService,
};

#[cfg(feature = "ports")]
use model_entity::EntityType;
#[cfg(feature = "ports")]
use model_notifications::{InviteToTeamMetadata, InviteePlan};
#[cfg(feature = "ports")]
use notification::domain::{models::SendNotificationRequestBuilder, service::NotificationIngress};

use crate::domain::{
    contacts_enqueuer::{ContactsEnqueuer, NoOpContactsEnqueuer},
    crm_enqueuer::CrmEnqueuer,
    crm_member_access::{CrmAccessRollout, DisabledCrmAccessRollout},
    customer_repo::CustomerRepository,
    events::{
        OwnedEntityMetadata, TeamAutoJoinDomainToggledMetadata, TeamCreatedMetadata,
        TeamDeletedMetadata, TeamInviteCreatedMetadata, TeamInviteRejectedMetadata,
        TeamInviteRevokedMetadata, TeamJoinMethod, TeamMacroEvent, TeamMemberJoinedMetadata,
        TeamMemberRemovedMetadata, TeamMemberRoleChangedMetadata, TeamUpdatedMetadata,
    },
    invite_rewards::{InviteRewardEvent, InviteRewarder, NoOpInviteRewarder},
    model::{
        CreateTeamError, CustomerError, DeleteTeamError, InviteUsersToTeamError,
        JoinTeamDirectlyError, JoinTeamError, PatchTeamCrmSettingsResponse, PatchTeamRequest,
        RemoveTeamInviteError, RemoveUserFromAllTeamsError, RemoveUserFromTeamError,
        RemovedTeamMember, RestorePermissionsForTeamMembersError,
        RevokePermissionsForTeamMembersError, SeatDowngrade, SeatPlan, SetTeamMemberPlanError,
        Team, TeamError, TeamInvite, TeamInviteDetails, TeamMember, TeamMembers, TeamRole,
        TeamWithMembers, ToggleAutoJoinDomainError, is_generic_email_domain, team_slug_from_name,
    },
    open_seat_release::{NoOpOpenSeatRelease, OpenSeatRelease, SeatPlanChange, SubscriptionStart},
    owned_entity_cleanup::{
        OwnedEntityCleanup, OwnedEntityCleanupError, UnwiredOwnedEntityCleanup, clear_team,
    },
    team_analytics::{NoOpTeamAnalytics, TeamAnalytics, TeamAnalyticsEvent},
    team_crm_settings_repo::TeamCrmSettingsRepository,
    team_repo::{TeamMembersService, TeamRepository, TeamService},
};

/// Most new invites a non-enterprise team may create in a rolling day.
const MAX_TEAM_INVITES_PER_DAY: usize = 50;

/// How long after an invite's last email it may be sent again: the invite
/// email's own rate-limit window, so a resend is never dropped by it.
#[cfg(feature = "ports")]
pub fn invite_resend_interval() -> std::time::Duration {
    use notification::domain::models::NotificationExtEmail;
    InviteToTeamMetadata::rate_limit_config().window
}

/// The roles a member of a paying or enterprise team holds: the team
/// subscriber role plus the tier role of their seat's plan.
fn team_member_roles_to_add(plan: SeatPlan) -> Vec<RoleId> {
    vec![RoleId::TeamSubscriber, plan.role()]
}

/// The roles stripped when a member leaves a team or its subscription lapses:
/// the team subscriber role and every seat plan's tier role.
fn team_member_roles_to_remove() -> Vec<RoleId> {
    std::iter::once(RoleId::TeamSubscriber)
        .chain(SeatPlan::ALL.iter().map(|plan| plan.role()))
        .collect()
}

/// Renewed seat plans may be reconciled without restoring revoked paid access.
#[derive(Clone, Copy)]
enum TeamBillingRoleUpdate {
    RestorePermissions,
    PreservePermissions,
}

/// Whether a direct join's seat goes on the team subscription.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SeatBilling {
    /// The join adds a seat to the team subscription.
    Billed,
    /// The seat is included: the join never reads or changes the subscription.
    Included,
}

/// Implementation of the TeamService using a TeamRepository
#[derive(Debug)]
pub struct TeamServiceImpl<
    TR,
    CR,
    CS,
    URPS,
    NI,
    CE,
    TCRMS,
    TA = NoOpTeamAnalytics,
    CNE = NoOpContactsEnqueuer,
    EB = NoopMacroEventBroker,
    OSR = NoOpOpenSeatRelease,
    OEC = UnwiredOwnedEntityCleanup,
> where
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
    /// The underlying team repository
    team_repository: TR,
    /// The underlying customer repository
    customer_repository: CR,
    /// The channel service
    channel_service: CS,
    /// The underlying user roles and permissions service
    user_roles_and_permissions_service: URPS,
    /// The notification ingress service
    notification_ingress: Arc<NI>,
    /// Outbound enqueuer for the populate / depopulate CRM backfills
    /// fired from `create_team` / `join_team` / `remove_user_from_team`.
    /// See [`CrmEnqueuer`].
    crm_enqueuer: CE,
    /// Legacy CRM settings repository retained for construction compatibility.
    /// Team-wide enable/disable commands no longer enroll mailboxes or purge rows.
    team_crm_settings_repository: TCRMS,
    /// Outbound port for best-effort team lifecycle analytics events.
    team_analytics: TA,
    /// Outbound port for contact connections created through team membership.
    contacts_enqueuer: CNE,
    /// Outbound port for best-effort team events.
    event_broker: EB,
    /// Outbound port that releases a removed member's open seat.
    open_seat_release: OSR,
    /// Outbound port that purges everything a team owns before the team is
    /// deleted. The default refuses, so an unwired service cannot delete teams.
    owned_entity_cleanup: OEC,
    /// Rewards whoever brought a new member onto the team.
    invite_rewarder: Arc<dyn InviteRewarder>,
    /// Gates preference changes until every membership writer is upgraded.
    crm_access_rollout: Arc<dyn CrmAccessRollout>,
}

fn channel_error_to_team_error(error: ChannelMutationErr) -> TeamError {
    TeamError::StorageLayerError(error.into())
}

impl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC> Clone
    for TeamServiceImpl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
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
    EB: MacroEventBroker + Clone,
    OSR: OpenSeatRelease,
    OEC: OwnedEntityCleanup,
{
    fn clone(&self) -> Self {
        Self {
            team_repository: self.team_repository.clone(),
            customer_repository: self.customer_repository.clone(),
            channel_service: self.channel_service.clone(),
            user_roles_and_permissions_service: self.user_roles_and_permissions_service.clone(),
            notification_ingress: self.notification_ingress.clone(),
            crm_enqueuer: self.crm_enqueuer.clone(),
            team_crm_settings_repository: self.team_crm_settings_repository.clone(),
            team_analytics: self.team_analytics.clone(),
            contacts_enqueuer: self.contacts_enqueuer.clone(),
            event_broker: self.event_broker.clone(),
            open_seat_release: self.open_seat_release.clone(),
            owned_entity_cleanup: self.owned_entity_cleanup.clone(),
            invite_rewarder: self.invite_rewarder.clone(),
            crm_access_rollout: self.crm_access_rollout.clone(),
        }
    }
}

impl<TR, CR, CS, URPS, NI, CE, TCRMS>
    TeamServiceImpl<
        TR,
        CR,
        CS,
        URPS,
        NI,
        CE,
        TCRMS,
        NoOpTeamAnalytics,
        NoOpContactsEnqueuer,
        NoopMacroEventBroker,
        NoOpOpenSeatRelease,
        UnwiredOwnedEntityCleanup,
    >
where
    TR: TeamRepository,
    CR: CustomerRepository,
    CS: ChannelService + Clone,
    URPS: UserRolesAndPermissionsService,
    NI: NotificationIngress,
    CE: CrmEnqueuer,
    TCRMS: TeamCrmSettingsRepository,
{
    /// Creates a new TeamService with no-op analytics.
    pub fn new(
        team_repository: TR,
        customer_repository: CR,
        channel_service: CS,
        user_roles_and_permissions_service: URPS,
        notification_ingress: Arc<NI>,
        crm_enqueuer: CE,
        team_crm_settings_repository: TCRMS,
    ) -> Self {
        Self::new_with_analytics(
            team_repository,
            customer_repository,
            channel_service,
            user_roles_and_permissions_service,
            notification_ingress,
            crm_enqueuer,
            team_crm_settings_repository,
            NoOpTeamAnalytics,
        )
    }
}

impl<TR, CR, CS, URPS, NI, CE, TCRMS, TA>
    TeamServiceImpl<
        TR,
        CR,
        CS,
        URPS,
        NI,
        CE,
        TCRMS,
        TA,
        NoOpContactsEnqueuer,
        NoopMacroEventBroker,
        NoOpOpenSeatRelease,
        UnwiredOwnedEntityCleanup,
    >
where
    TR: TeamRepository,
    CR: CustomerRepository,
    CS: ChannelService + Clone,
    URPS: UserRolesAndPermissionsService,
    NI: NotificationIngress,
    CE: CrmEnqueuer,
    TCRMS: TeamCrmSettingsRepository,
    TA: TeamAnalytics,
{
    /// Creates a new TeamService with an analytics implementation.
    #[allow(
        clippy::too_many_arguments,
        reason = "constructor mirrors TeamServiceImpl::new plus analytics port"
    )]
    pub fn new_with_analytics(
        team_repository: TR,
        customer_repository: CR,
        channel_service: CS,
        user_roles_and_permissions_service: URPS,
        notification_ingress: Arc<NI>,
        crm_enqueuer: CE,
        team_crm_settings_repository: TCRMS,
        team_analytics: TA,
    ) -> Self {
        Self {
            team_repository,
            customer_repository,
            channel_service,
            user_roles_and_permissions_service,
            notification_ingress,
            crm_enqueuer,
            team_crm_settings_repository,
            team_analytics,
            contacts_enqueuer: NoOpContactsEnqueuer,
            event_broker: NoopMacroEventBroker,
            open_seat_release: NoOpOpenSeatRelease,
            owned_entity_cleanup: UnwiredOwnedEntityCleanup,
            invite_rewarder: Arc::new(NoOpInviteRewarder),
            crm_access_rollout: Arc::new(DisabledCrmAccessRollout),
        }
    }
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
    /// Adds the user to the team without an email invite (domain auto-join
    /// or invite link), then runs the same billing / roles / channels side
    /// effects as `join_team`, rolling the membership back if any of them
    /// fail. Returns None when the user is already a member.
    #[tracing::instrument(skip(self, user_id, join_method), fields(join_method = <&str>::from(&join_method)), err)]
    async fn join_team_directly(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
        join_method: TeamJoinMethod,
        seat_billing: SeatBilling,
    ) -> Result<Option<TeamMember<'static>>, JoinTeamDirectlyError> {
        let team_id = *team_id;

        let enterprise = self
            .team_repository
            .get_team_enterprise_status(&team_id)
            .await?;

        // An included seat still gets the premium roles of a paying team, but
        // only reads whether the team pays: it never touches the subscription.
        let included_on_paying_team = match seat_billing {
            SeatBilling::Included if !enterprise => {
                let paying = self
                    .team_repository
                    .get_team_payment_status(&team_id)
                    .await?;
                let subscribed = self
                    .team_repository
                    .get_team_subscription_id(&team_id)
                    .await?
                    .is_some();
                paying && subscribed
            }
            SeatBilling::Included | SeatBilling::Billed => false,
        };

        // Add the user to the team directly (no invite), then run the same
        // billing / roles / channels side effects as join_team, rolling
        // the membership back if any of them fail.
        let Some(mut team_member) = self
            .team_repository
            .add_user_to_team(&team_id, user_id, seat_billing == SeatBilling::Included)
            .await?
        else {
            tracing::info!(%team_id, %user_id, "skipping direct team join: user is already a member");
            return Ok(None);
        };

        // The subscription the join added a seat to, if any.
        let subscription_id = if enterprise || seat_billing == SeatBilling::Included {
            None
        } else {
            let team_payment_status =
                match self.team_repository.get_team_payment_status(&team_id).await {
                    Ok(team_payment_status) => team_payment_status,
                    Err(error) => {
                        self.rollback_add_user_to_team(
                            &team_id,
                            user_id,
                            "getting team payment status",
                        )
                        .await;
                        return Err(error.into());
                    }
                };

            if !team_payment_status {
                // If the team has a subscription id and they are set to not paying continue to error
                let team_subscription_id = match self
                    .team_repository
                    .get_team_subscription_id(&team_id)
                    .await
                {
                    Ok(team_subscription_id) => team_subscription_id,
                    Err(error) => {
                        self.rollback_add_user_to_team(
                            &team_id,
                            user_id,
                            "getting team subscription id",
                        )
                        .await;
                        return Err(error.into());
                    }
                };

                if team_subscription_id.is_some() {
                    self.rollback_add_user_to_team(&team_id, user_id, "the payment status check")
                        .await;
                    return Err(JoinTeamError::TeamError(TeamError::TeamNotPaying).into());
                }

                if let Err(e) = self
                    .backfill_legacy_team_subscription(&team_id, Some(user_id))
                    .await
                {
                    self.rollback_add_user_to_team(
                        &team_id,
                        user_id,
                        "backfilling team subscription",
                    )
                    .await;
                    return Err(e.into_join_team_error().into());
                }
            }

            let team_subscription_id = match self
                .team_repository
                .get_team_subscription_id(&team_id)
                .await
            {
                Ok(team_subscription_id) => team_subscription_id,
                Err(error) => {
                    self.rollback_add_user_to_team(&team_id, user_id, "getting team subscription")
                        .await;
                    return Err(error.into());
                }
            };

            match team_subscription_id {
                // Free membership never creates a paid seat or grants premium roles.
                None => None,
                Some(subscription_id) => {
                    match self
                        .joining_seat_plan(&team_id, user_id, &subscription_id, team_member.plan)
                        .await
                    {
                        Ok(plan) => team_member.plan = plan,
                        Err(e) => {
                            self.rollback_add_user_to_team(
                                &team_id,
                                user_id,
                                "choosing the seat plan",
                            )
                            .await;
                            return Err(e.into());
                        }
                    }
                    if let Err(e) = self
                        .customer_repository
                        .increment_seat_count(&subscription_id, team_member.plan, 1)
                        .await
                    {
                        self.rollback_add_user_to_team(
                            &team_id,
                            user_id,
                            "incrementing seat count",
                        )
                        .await;
                        return Err(JoinTeamError::CustomerError(e).into());
                    }

                    Some(subscription_id)
                }
            }
        };

        // Premium roles come with a paid or enterprise team; free-team
        // members keep their existing (free) entitlements.
        let grants_premium = enterprise || subscription_id.is_some() || included_on_paying_team;
        let roles_to_add = team_member_roles_to_add(team_member.plan);

        if grants_premium {
            // subscribe the user to professional features from the TeamSubscriber role and the role associated with their tier
            let roles = non_empty::NonEmpty::new(roles_to_add.as_slice()).unwrap();

            if let Err(e) = self
                .user_roles_and_permissions_service
                .dangerous_upsert_roles_for_user(user_id, roles)
                .await
            {
                if let Some(subscription_id) = subscription_id.as_ref() {
                    self.customer_repository
                        .decrement_seat_count(subscription_id, team_member.plan, 1)
                        .await
                        .inspect_err(|rollback_err| {
                            tracing::error!(
                                error=?rollback_err,
                                "unable to rollback customer seat count after adding team member roles failed"
                            );
                        })
                        .ok();
                }
                self.rollback_add_user_to_team(&team_id, user_id, "adding team member roles")
                    .await;
                return Err(JoinTeamError::AddRolesToUserError(e).into());
            }
        }

        if let Err(e) = self
            .channel_service
            .auto_join_by_team_id(&team_id, user_id)
            .await
        {
            if grants_premium {
                let roles = non_empty::NonEmpty::new(roles_to_add.as_slice()).unwrap();
                self.user_roles_and_permissions_service
                    .dangerous_remove_roles_from_user(user_id, &roles)
                    .await
                    .inspect_err(|rollback_err| {
                        tracing::error!(
                            error=?rollback_err,
                            "unable to rollback team member roles after adding team member to channels failed"
                        );
                    })
                    .ok();
            }
            if let Some(subscription_id) = subscription_id.as_ref() {
                self.customer_repository
                    .decrement_seat_count(subscription_id, team_member.plan, 1)
                    .await
                    .inspect_err(|rollback_err| {
                        tracing::error!(
                            error=?rollback_err,
                            "unable to rollback customer seat count after adding team member to channels failed"
                        );
                    })
                    .ok();
            }
            self.rollback_add_user_to_team(&team_id, user_id, "adding team member to channels")
                .await;
            return Err(JoinTeamError::TeamError(channel_error_to_team_error(e)).into());
        }

        // Best-effort: ask the email service to seed CRM tables from this
        // user's historical sent mail, same as join_team.
        if let Err(e) = self
            .crm_enqueuer
            .enqueue_populate_crm_for_user(user_id)
            .await
        {
            tracing::error!(
                error = ?e,
                team_id = %team_id,
                macro_id = %user_id,
                "Failed to enqueue PopulateCrmForUser after a direct team join; CRM tables will not be seeded from sent-mail history (per-message fan-out will still cover future sends)"
            );
        }

        let teammate_ids = self.teammate_ids_except(&team_id, user_id).await;
        self.enqueue_joining_user_contacts(user_id, &teammate_ids)
            .await;
        self.send_teammates_changed(&team_id, user_id, &teammate_ids)
            .await;

        // NOTE: no TeamJoined analytics event here - that event is tied to
        // the team invite that was accepted, and a direct join has none.
        self.publish_team_event(&TeamMacroEvent::member_joined(TeamMemberJoinedMetadata {
            team_id,
            member_id: team_member.user_id.clone().into_owned(),
            teammate_ids,
            role: team_member.role,
            join_method,
        }));

        Ok(Some(team_member))
    }

    /// Reconcile while the caller holds the owning team billing guard.
    async fn reconcile_team_billing_locked(
        &self,
        team_id: &uuid::Uuid,
        started: Option<SubscriptionStart>,
        role_update: TeamBillingRoleUpdate,
    ) -> Result<(), RestorePermissionsForTeamMembersError> {
        let subscription = self
            .team_repository
            .get_team_subscription_id(team_id)
            .await?;
        // A team that starts paying pays for every member: a team is
        // either entirely free or entirely paid.
        if started.is_some()
            && let Some(id) = subscription.as_ref()
        {
            self.bill_every_member_locked::<RestorePermissionsForTeamMembersError>(
                team_id, id, None,
            )
            .await?;
        }
        let renewed = if let Some(id) = subscription.as_ref() {
            self.customer_repository.renewed_seat_plans(id).await?
        } else {
            Vec::new()
        };
        let mut members = self.team_repository.get_team_members(team_id).await?;
        for member in &mut members {
            if let Some((_, plan)) = renewed
                .iter()
                .find(|(user, _)| user == member.user_id.as_ref())
            {
                self.team_repository
                    .patch_team_member_plan(team_id, &member.user_id, *plan)
                    .await?;
                member.plan = *plan;
            }
        }

        if members.is_empty() {
            return Ok(());
        }

        for member in members {
            if matches!(role_update, TeamBillingRoleUpdate::PreservePermissions) {
                if !renewed
                    .iter()
                    .any(|(user, _)| user == member.user_id.as_ref())
                {
                    continue;
                }
                let roles = self
                    .user_roles_and_permissions_service
                    .get_user_roles(&member.user_id)
                    .await?;
                if !roles.contains(&RoleId::TeamSubscriber) {
                    continue;
                }
            }
            if let Some(started) = started {
                let previous_roles = self
                    .user_roles_and_permissions_service
                    .get_user_roles(&member.user_id)
                    .await?;
                let from = previous_roles
                    .iter()
                    .any(RoleId::is_paid_subscription)
                    .then(|| SeatPlan::from_roles(&previous_roles));
                // Reset before stamping roles so a storage failure retains the
                // source tier and the same upgrade can be retried safely.
                self.open_seat_release
                    .change_plan(
                        &member.user_id,
                        SeatPlanChange {
                            from,
                            to: member.plan,
                            at: started.at,
                            period: Some((started.period_start, started.period_end)),
                        },
                    )
                    .await
                    .map_err(|error| {
                        RestorePermissionsForTeamMembersError::UsageReset(Box::new(error))
                    })?;
            }
            let roles = match role_update {
                TeamBillingRoleUpdate::RestorePermissions => team_member_roles_to_add(member.plan),
                TeamBillingRoleUpdate::PreservePermissions => vec![member.plan.role()],
            };
            self.stamp_seat_roles(&member, &roles)
                .await
                .map_err(RestorePermissionsForTeamMembersError::AddRolesToUserError)?;
        }

        if !renewed.is_empty()
            && let Some(id) = subscription.as_ref()
        {
            self.customer_repository
                .acknowledge_renewed_seat_plans(id)
                .await?;
        }

        Ok(())
    }

    /// Bills a seat for every member of a team that has just started
    /// paying, all on the one plan its subscription was bought at: a team is
    /// either entirely free or entirely paid. Each member's seat moves to
    /// that plan, and the subscription bills one seat per member, so a member
    /// who joined while checkout was open is billed too. Included seats
    /// (agent teammates) are neither counted nor changed. `except` leaves
    /// out a member whose own join is about to bill their seat.
    ///
    /// Returns the members it billed, on their new plan. A subscription that
    /// already bills more than one plan was split per member after it
    /// started, so it is left as it is and nobody is returned. The caller
    /// holds the team billing guard.
    async fn bill_every_member_locked<E>(
        &self,
        team_id: &uuid::Uuid,
        subscription_id: &stripe::SubscriptionId,
        except: Option<&MacroUserIdStr<'_>>,
    ) -> Result<Vec<TeamMember<'static>>, E>
    where
        E: From<TeamError> + From<CustomerError>,
    {
        let seats = self
            .customer_repository
            .seat_counts(subscription_id)
            .await?;
        let mut plans = seats.keys().copied();
        let (Some(plan), None) = (plans.next(), plans.next()) else {
            tracing::warn!(
                team_id = %team_id,
                subscription_id = %subscription_id,
                plans = seats.len(),
                "team subscription does not bill exactly one plan; leaving its seats as they are"
            );
            return Ok(Vec::new());
        };

        let mut members = self
            .team_repository
            .get_billable_team_members(team_id)
            .await?;
        members.retain(|member| except.is_none_or(|user| member.user_id.as_ref() != user.as_ref()));
        for member in &mut members {
            if member.plan != plan {
                self.team_repository
                    .patch_team_member_plan(team_id, &member.user_id, plan)
                    .await?;
                member.plan = plan;
            }
        }

        let quantity = u64::try_from(members.len())
            .map_err(|error| TeamError::StorageLayerError(error.into()))?;
        if quantity > 0 {
            self.customer_repository
                .set_seat_count(subscription_id, plan, quantity)
                .await?;
        }
        tracing::info!(
            team_id = %team_id,
            subscription_id = %subscription_id,
            plan = %plan,
            billed_seats = quantity,
            previously_billed = seats.get(&plan).copied().unwrap_or(0),
            "billed every team member"
        );
        Ok(members)
    }

    /// Gives a member `roles` and drops the tier roles their seat's plan
    /// does not grant, so they hold exactly one tier role.
    async fn stamp_seat_roles(
        &self,
        member: &TeamMember<'_>,
        roles: &[RoleId],
    ) -> Result<(), UserRolesAndPermissionsError> {
        if let Ok(roles) = non_empty::NonEmpty::new(roles) {
            self.user_roles_and_permissions_service
                .dangerous_upsert_roles_for_user(&member.user_id, roles)
                .await?;
        }
        let stale_tier_roles = member.plan.other_tier_roles();
        if let Ok(stale_tier_roles) = non_empty::NonEmpty::new(stale_tier_roles.as_slice()) {
            self.user_roles_and_permissions_service
                .dangerous_remove_roles_from_user(&member.user_id, &stale_tier_roles)
                .await?;
        }
        Ok(())
    }

    /// Replaces the contacts enqueuer while preserving every other service dependency.
    pub fn with_contacts_enqueuer<CNE2>(
        self,
        contacts_enqueuer: CNE2,
    ) -> TeamServiceImpl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE2, EB, OSR, OEC>
    where
        CNE2: ContactsEnqueuer,
    {
        TeamServiceImpl {
            team_repository: self.team_repository,
            customer_repository: self.customer_repository,
            channel_service: self.channel_service,
            user_roles_and_permissions_service: self.user_roles_and_permissions_service,
            notification_ingress: self.notification_ingress,
            crm_enqueuer: self.crm_enqueuer,
            team_crm_settings_repository: self.team_crm_settings_repository,
            team_analytics: self.team_analytics,
            contacts_enqueuer,
            event_broker: self.event_broker,
            open_seat_release: self.open_seat_release,
            owned_entity_cleanup: self.owned_entity_cleanup,
            invite_rewarder: self.invite_rewarder,
            crm_access_rollout: self.crm_access_rollout,
        }
    }

    /// Replaces the event broker while preserving every other service dependency.
    pub fn with_event_broker<EB2>(
        self,
        event_broker: EB2,
    ) -> TeamServiceImpl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB2, OSR, OEC>
    where
        EB2: MacroEventBroker,
    {
        TeamServiceImpl {
            team_repository: self.team_repository,
            customer_repository: self.customer_repository,
            channel_service: self.channel_service,
            user_roles_and_permissions_service: self.user_roles_and_permissions_service,
            notification_ingress: self.notification_ingress,
            crm_enqueuer: self.crm_enqueuer,
            team_crm_settings_repository: self.team_crm_settings_repository,
            team_analytics: self.team_analytics,
            contacts_enqueuer: self.contacts_enqueuer,
            event_broker,
            open_seat_release: self.open_seat_release,
            owned_entity_cleanup: self.owned_entity_cleanup,
            invite_rewarder: self.invite_rewarder,
            crm_access_rollout: self.crm_access_rollout,
        }
    }

    /// Replaces the open-seat release while preserving every other service dependency.
    pub fn with_open_seat_release<OSR2>(
        self,
        open_seat_release: OSR2,
    ) -> TeamServiceImpl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR2, OEC>
    where
        OSR2: OpenSeatRelease,
    {
        TeamServiceImpl {
            team_repository: self.team_repository,
            customer_repository: self.customer_repository,
            channel_service: self.channel_service,
            user_roles_and_permissions_service: self.user_roles_and_permissions_service,
            notification_ingress: self.notification_ingress,
            crm_enqueuer: self.crm_enqueuer,
            team_crm_settings_repository: self.team_crm_settings_repository,
            team_analytics: self.team_analytics,
            contacts_enqueuer: self.contacts_enqueuer,
            event_broker: self.event_broker,
            open_seat_release,
            owned_entity_cleanup: self.owned_entity_cleanup,
            invite_rewarder: self.invite_rewarder,
            crm_access_rollout: self.crm_access_rollout,
        }
    }

    /// Supply the rollout gate for CRM preference writes. Read enforcement is unconditional.
    pub fn with_crm_access_rollout(mut self, rollout: Arc<dyn CrmAccessRollout>) -> Self {
        self.crm_access_rollout = rollout;
        self
    }

    /// Replaces the rewarder for whoever brought a new member onto a team.
    pub fn with_invite_rewarder(mut self, invite_rewarder: Arc<dyn InviteRewarder>) -> Self {
        self.invite_rewarder = invite_rewarder;
        self
    }

    /// Rewards `inviter` for `joined`, best-effort: the join already happened.
    pub(crate) async fn reward_inviter(
        &self,
        inviter: &MacroUserIdStr<'_>,
        joined: &MacroUserIdStr<'_>,
        event_key: String,
    ) {
        if inviter == joined {
            return;
        }
        let event = InviteRewardEvent {
            inviter: inviter.clone().into_owned(),
            joined: joined.clone().into_owned(),
            event_key,
        };
        if let Err(error) = self.invite_rewarder.reward_inviter(event).await {
            tracing::error!(
                error = ?error,
                inviter = %inviter,
                "failed to reward the inviter for a team join"
            );
        }
    }

    /// Replaces the owned-entity cleanup that team deletion purges through
    /// while preserving every other service dependency.
    pub fn with_owned_entity_cleanup<OEC2>(
        self,
        owned_entity_cleanup: OEC2,
    ) -> TeamServiceImpl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC2>
    where
        OEC2: OwnedEntityCleanup,
    {
        TeamServiceImpl {
            team_repository: self.team_repository,
            customer_repository: self.customer_repository,
            channel_service: self.channel_service,
            user_roles_and_permissions_service: self.user_roles_and_permissions_service,
            notification_ingress: self.notification_ingress,
            crm_enqueuer: self.crm_enqueuer,
            team_crm_settings_repository: self.team_crm_settings_repository,
            team_analytics: self.team_analytics,
            contacts_enqueuer: self.contacts_enqueuer,
            event_broker: self.event_broker,
            open_seat_release: self.open_seat_release,
            owned_entity_cleanup,
            invite_rewarder: self.invite_rewarder,
            crm_access_rollout: self.crm_access_rollout,
        }
    }

    async fn restore_after_channels_left(
        &self,
        removed_member: &RemovedTeamMember<'_>,
        seat_included: bool,
        subscription_id: Option<&stripe::SubscriptionId>,
        user_id: &MacroUserIdStr<'_>,
        left_channel_ids: &[uuid::Uuid],
        failed_step: &'static str,
    ) {
        self.channel_service
            .restore_by_channel_ids(user_id, left_channel_ids)
            .await
            .inspect_err(|rollback_err| {
                tracing::error!(
                    error = ?rollback_err,
                    failed_step,
                    "unable to rollback team channel membership after {failed_step} failed"
                );
            })
            .ok();
        if let Some(subscription_id) = subscription_id {
            self.customer_repository
                .increment_seat_count(subscription_id, removed_member.member.plan, 1)
                .await
                .inspect_err(|rollback_err| {
                    tracing::error!(
                        error = ?rollback_err,
                        failed_step,
                        "unable to rollback customer seat count after {failed_step} failed"
                    );
                })
                .ok();
        }
        self.team_repository
            .rollback_remove_user_from_team(removed_member, seat_included)
            .await
            .inspect_err(|rollback_err| {
                tracing::error!(
                    error = ?rollback_err,
                    failed_step,
                    "unable to rollback removed team member after {failed_step} failed"
                );
            })
            .ok();
    }

    /// Restore a removed seat's pending downgrade after membership and seat rollback.
    async fn restore_pending_seat_change(
        &self,
        subscription_id: Option<&stripe::SubscriptionId>,
        user_id: &MacroUserIdStr<'_>,
        pending_downgrade: Option<SeatDowngrade>,
    ) {
        if let (Some(subscription), Some(downgrade)) = (subscription_id, pending_downgrade) {
            self.customer_repository
                .schedule_seat_plan(subscription, user_id, Some(downgrade))
                .await
                .inspect_err(|error| {
                    tracing::error!(
                        error = ?error,
                        user_id = %user_id,
                        "unable to restore pending seat downgrade after member removal failed"
                    );
                })
                .ok();
        }
    }

    /// Deletes `team_id` on behalf of `actor_user_id`. Purges everything the
    /// team and its bots own, cancels the team subscription, deletes the team
    /// with its memberships, bots, and grants, publishes `team.deleted`, and
    /// strips the team subscriber role from members who are on no other team.
    ///
    /// A failed purge stops before billing and the team row, so the team stays
    /// intact and deleting it again resumes where this attempt stopped.
    async fn delete_team_as(
        &self,
        team_id: uuid::Uuid,
        actor_user_id: MacroUserIdStr<'static>,
    ) -> Result<(), DeleteTeamError> {
        let members = self.team_repository.get_all_team_members(&team_id).await?;
        let member_user_ids: Vec<_> = members
            .iter()
            .map(|member| member.user_id.clone().into_owned())
            .collect();

        let cleared = clear_team(&self.owned_entity_cleanup, team_id)
            .await
            .map_err(DeleteTeamError::OwnedEntityCleanup)?;
        // Computers outlive the team row: release them first so their billing
        // items, guests and harnesses go through their own lifecycle.
        self.owned_entity_cleanup
            .release_computers(team_id)
            .await
            .map_err(|source| {
                DeleteTeamError::OwnedEntityCleanup(OwnedEntityCleanupError::ReleaseComputers {
                    source: Box::new(source),
                })
            })?;

        let subscription_id = self
            .team_repository
            .get_team_subscription_id(&team_id)
            .await?;
        if let Some(subscription_id) = subscription_id {
            // Cancel subscription
            self.customer_repository
                .cancel_subscription(&subscription_id)
                .await
                .map_err(DeleteTeamError::CustomerError)?;
        }

        self.team_repository
            .delete_team(&cleared)
            .await
            .map_err(DeleteTeamError::TeamError)?;
        // Every member lost every other member as a teammate.
        if member_user_ids.len() > 1 {
            self.send_directory_changed(&team_id, member_user_ids.clone(), member_user_ids.clone())
                .await;
        }
        self.publish_team_event(&TeamMacroEvent::deleted(TeamDeletedMetadata {
            team_id,
            actor_user_id,
            member_user_ids,
            bot_ids: cleared.bot_ids().to_vec(),
            owned_entities: cleared
                .purged()
                .iter()
                .map(OwnedEntityMetadata::from)
                .collect(),
        }));

        // Remove roles for team members
        let roles = vec![RoleId::TeamSubscriber];
        let roles = non_empty::NonEmpty::new(roles.as_slice()).unwrap();

        // TODO: speed this up
        for member in members {
            if !self
                .team_repository
                .is_user_member_of_team(&member.user_id)
                .await?
            {
                self.user_roles_and_permissions_service
                    .dangerous_remove_roles_from_user(&member.user_id, &roles)
                    .await
                    .map_err(DeleteTeamError::RemoveRolesFromUserError)?;
            }
        }

        Ok(())
    }

    /// Removes `user_id` from `team_id` on behalf of `removed_by_id`, rolling
    /// back every completed side effect when a later one fails.
    async fn remove_member(
        &self,
        team_id: uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
        removed_by_id: MacroUserIdStr<'static>,
    ) -> Result<(), RemoveUserFromTeamError> {
        let enterprise = self
            .team_repository
            .get_team_enterprise_status(&team_id)
            .await?;

        let _billing = self.customer_repository.lock_team_billing(&team_id).await?;
        // An included seat was never on the subscription, so removing it
        // leaves billing alone.
        let seat_included = self
            .team_repository
            .is_seat_included(&team_id, user_id)
            .await?;
        let subscription_id = if enterprise || seat_included {
            None
        } else {
            self.team_repository
                .get_team_subscription_id(&team_id)
                .await?
        };
        // Stripe may have entered the downgrade phase before its webhook arrives.
        // Remove the effective seat plan, rather than decrementing its old price.
        if let Some(subscription) = subscription_id.as_ref()
            && !self
                .customer_repository
                .renewed_seat_plans(subscription)
                .await?
                .is_empty()
        {
            self.reconcile_team_billing_locked(
                &team_id,
                None,
                TeamBillingRoleUpdate::PreservePermissions,
            )
            .await
            .map_err(anyhow::Error::from)?;
        }

        let roles_to_remove = team_member_roles_to_remove();
        let current_roles = self
            .user_roles_and_permissions_service
            .get_user_roles(user_id)
            .await
            .map_err(RemoveUserFromTeamError::RemoveRolesFromUserError)?;
        let roles_to_restore: Vec<RoleId> = roles_to_remove
            .iter()
            .filter(|role| current_roles.contains(*role))
            .cloned()
            .collect();

        let pending_plan = if let Some(subscription) = subscription_id.as_ref() {
            self.customer_repository
                .pending_seat_plan(subscription, user_id)
                .await?
                .map(|change| change.plan)
        } else {
            None
        };
        let removed_member = match self
            .team_repository
            .remove_user_from_team(&team_id, user_id)
            .await
        {
            Ok(removed_member) => removed_member,
            Err(RemoveUserFromTeamError::UserNotInTeam) => {
                if let Err(error) = self.open_seat_release.release(team_id, user_id).await {
                    return Err(RemoveUserFromTeamError::OpenSeatRelease(Box::new(error)));
                }
                return Err(RemoveUserFromTeamError::UserNotInTeam);
            }
            Err(error) => return Err(error),
        };
        let pending_downgrade = pending_plan.map(|to| SeatDowngrade {
            from: removed_member.member.plan,
            to,
        });

        if let Some(subscription_id) = subscription_id.as_ref()
            && let Err(e) = async {
                self.customer_repository
                    .schedule_seat_plan(subscription_id, user_id, None)
                    .await?;
                self.customer_repository
                    .decrement_seat_count(subscription_id, removed_member.member.plan, 1)
                    .await
            }
            .await
        {
            self.team_repository
                .rollback_remove_user_from_team(&removed_member, seat_included)
                .await
                .inspect_err(|rollback_err| {
                    tracing::error!(
                        error=?rollback_err,
                        "unable to rollback removed team member after decrementing seat count failed"
                    );
                })
                .ok();
            self.restore_pending_seat_change(Some(subscription_id), user_id, pending_downgrade)
                .await;
            return Err(RemoveUserFromTeamError::CustomerError(e));
        }

        let left_channel_ids = match self
            .channel_service
            .leave_by_team_id(&team_id, user_id)
            .await
        {
            Ok(channel_ids) => channel_ids,
            Err(error) => {
                if let Some(subscription_id) = subscription_id.as_ref() {
                    self.customer_repository
                        .increment_seat_count(subscription_id, removed_member.member.plan, 1)
                        .await
                        .inspect_err(|rollback_err| {
                            tracing::error!(
                                error=?rollback_err,
                                "unable to rollback customer seat count after removing team member from channels failed"
                            );
                        })
                        .ok();
                }
                self.team_repository
                    .rollback_remove_user_from_team(&removed_member, seat_included)
                    .await
                    .inspect_err(|rollback_err| {
                        tracing::error!(
                            error=?rollback_err,
                            "unable to rollback removed team member after removing team member from channels failed"
                        );
                    })
                    .ok();
                self.restore_pending_seat_change(
                    subscription_id.as_ref(),
                    user_id,
                    pending_downgrade,
                )
                .await;
                return Err(RemoveUserFromTeamError::TeamError(
                    channel_error_to_team_error(error),
                ));
            }
        };

        let roles = non_empty::NonEmpty::new(roles_to_remove.as_slice()).unwrap();

        if let Err(e) = self
            .user_roles_and_permissions_service
            .dangerous_remove_roles_from_user(user_id, &roles)
            .await
        {
            self.restore_after_channels_left(
                &removed_member,
                seat_included,
                subscription_id.as_ref(),
                user_id,
                &left_channel_ids,
                "removing team member roles",
            )
            .await;
            self.restore_pending_seat_change(subscription_id.as_ref(), user_id, pending_downgrade)
                .await;
            return Err(RemoveUserFromTeamError::RemoveRolesFromUserError(e));
        }

        if let Err(error) = self.open_seat_release.release(team_id, user_id).await {
            if let Ok(restore) = non_empty::NonEmpty::new(roles_to_restore.as_slice()) {
                self.user_roles_and_permissions_service
                    .dangerous_upsert_roles_for_user(user_id, restore)
                    .await
                    .inspect_err(|rollback_err| {
                        tracing::error!(
                            error = ?rollback_err,
                            "unable to restore member roles after releasing the open seat failed"
                        );
                    })
                    .ok();
            }
            self.restore_after_channels_left(
                &removed_member,
                seat_included,
                subscription_id.as_ref(),
                user_id,
                &left_channel_ids,
                "releasing the open seat",
            )
            .await;
            self.restore_pending_seat_change(subscription_id.as_ref(), user_id, pending_downgrade)
                .await;
            return Err(RemoveUserFromTeamError::OpenSeatRelease(Box::new(error)));
        }

        // Best-effort: ask the email service to tear down CRM rows
        // sourced from this user's email link. Log and swallow failures
        // - the removal is already committed and the email-service
        // handler is idempotent, so a missed enqueue can be retried
        // without leaving the system in an inconsistent state. Team
        // deletion is handled separately via the
        // `crm_companies.team_id` FK cascade and does NOT route through
        // this enqueuer.
        if let Err(e) = self
            .crm_enqueuer
            .enqueue_depopulate_crm_for_user(&team_id, user_id)
            .await
        {
            tracing::error!(
                error = ?e,
                team_id = %team_id,
                macro_id = %user_id,
                "Failed to enqueue DepopulateCrmForUser after remove_user_from_team; CRM rows owned by the removed user's link will be left in place until manual cleanup"
            );
        }

        let remaining_members = self.teammate_ids_except(&team_id, user_id).await;
        self.send_teammates_changed(&team_id, user_id, &remaining_members)
            .await;

        self.track_team_analytics_event(TeamAnalyticsEvent::TeamLeft {
            team_id,
            member_id: removed_member.member.user_id.clone().into_owned(),
            removed_by_id: removed_by_id.clone(),
            role: removed_member.member.role,
        })
        .await;
        self.publish_team_event(&TeamMacroEvent::member_removed(TeamMemberRemovedMetadata {
            team_id,
            member_id: removed_member.member.user_id.into_owned(),
            removed_by: removed_by_id,
            role: removed_member.member.role,
        }));

        Ok(())
    }

    #[allow(
        dead_code,
        reason = "team mutations publish events in follow-up changes"
    )]
    fn publish_team_event(&self, event: &TeamMacroEvent) {
        drop(self.event_broker.send_event(event).inspect_err(|error| {
            tracing::error!(error = ?error, "failed to schedule team event");
        }));
    }

    async fn track_team_analytics_event(&self, event: TeamAnalyticsEvent) {
        self.team_analytics
            .track_team_event(event)
            .await
            .inspect_err(|error| {
                tracing::error!(
                    error = ?error,
                    "failed to track team analytics event"
                );
            })
            .ok();
    }

    async fn teammate_ids_except(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> Vec<MacroUserIdStr<'static>> {
        let Some(team_with_members) = self
            .team_repository
            .get_team_by_id(team_id)
            .await
            .inspect_err(|error| {
                tracing::error!(
                    error = ?error,
                    team_id = %team_id,
                    user_id = %user_id,
                    "failed to load team roster for membership side effects"
                );
            })
            .ok()
        else {
            return Vec::new();
        };

        let joining_user = user_id.clone().into_owned();
        let mut teammate_ids = std::iter::once(team_with_members.team.owner_id)
            .chain(
                team_with_members
                    .members
                    .into_iter()
                    .map(|member| member.user_id),
            )
            .filter(|teammate| teammate != &joining_user)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        teammate_ids.sort_by(|a, b| a.as_ref().cmp(b.as_ref()));
        teammate_ids
    }

    async fn enqueue_joining_user_contacts(
        &self,
        user_id: &MacroUserIdStr<'_>,
        teammate_ids: &[MacroUserIdStr<'static>],
    ) {
        if teammate_ids.is_empty() {
            return;
        }

        let joining_user = user_id.clone().into_owned();
        let connections = teammate_ids
            .iter()
            .cloned()
            .map(|teammate| (joining_user.clone(), teammate))
            .collect::<Vec<_>>();

        self.contacts_enqueuer
            .enqueue_contact_connections(connections)
            .await
            .inspect_err(|error| {
                tracing::error!(
                    error = ?error,
                    user_id = %user_id,
                    "failed to enqueue team contact connections"
                );
            })
            .ok();
    }

    /// Tells `member` and `roster` that they gained or lost each other as
    /// teammates: everyone on the roster re-reads `member`, and `member`
    /// re-reads the roster. Same shape for a join and a removal.
    async fn send_teammates_changed(
        &self,
        team_id: &uuid::Uuid,
        member: &MacroUserIdStr<'_>,
        roster: &[MacroUserIdStr<'static>],
    ) {
        if roster.is_empty() {
            return;
        }

        let member = member.clone().into_owned();
        self.send_directory_changed(team_id, roster.to_vec(), vec![member.clone()])
            .await;
        self.send_directory_changed(team_id, vec![member], roster.to_vec())
            .await;
    }

    /// Best-effort, like the other contacts side effects: the membership is
    /// already committed, and the clients' periodic scan covers a missed
    /// message.
    async fn send_directory_changed(
        &self,
        team_id: &uuid::Uuid,
        users: Vec<MacroUserIdStr<'static>>,
        changed: Vec<MacroUserIdStr<'static>>,
    ) {
        self.contacts_enqueuer
            .directory_changed(users, changed)
            .await
            .inspect_err(|error| {
                tracing::error!(
                    error = ?error,
                    team_id = %team_id,
                    "failed to enqueue team directory change"
                );
            })
            .ok();
    }

    /// Backfills legacy teams that were created without a team subscription id.
    /// A team whose owner has no Stripe customer, or no active or trialing
    /// subscription, is a free team rather than an error, and its size does
    /// not require an upgrade. Returns whether the team now pays through the
    /// owner's subscription; linking it bills every member already on the
    /// team except `joining`, whose join bills their own seat.
    #[tracing::instrument(skip(self, joining), fields(outcome = tracing::field::Empty), err)]
    async fn backfill_legacy_team_subscription(
        &self,
        team_id: &uuid::Uuid,
        joining: Option<&MacroUserIdStr<'_>>,
    ) -> Result<bool, GetTeamSubscriptionError> {
        let team_owner = self
            .team_repository
            .get_team_by_id(team_id)
            .await
            .map_err(GetTeamSubscriptionError::Team)?
            .team
            .owner_id;

        let Some(customer_id) = self
            .team_repository
            .get_stripe_customer_id(&team_owner)
            .await
            .map_err(GetTeamSubscriptionError::Team)?
        else {
            tracing::Span::current().record("outcome", "no_customer");
            return Ok(false);
        };

        let Some(subscription_id) = self
            .customer_repository
            .get_subscription_id_for_customer(&customer_id)
            .await
            .map_err(GetTeamSubscriptionError::Customer)?
        else {
            tracing::Span::current().record("outcome", "no_subscription");
            return Ok(false);
        };

        self.customer_repository
            .convert_subscription_to_team(&subscription_id, team_id, &team_owner)
            .await
            .map_err(GetTeamSubscriptionError::Customer)?;

        self.team_repository
            .update_team_subscription(team_id, &subscription_id)
            .await
            .map_err(GetTeamSubscriptionError::Team)?;

        self.team_repository
            .update_team_payment_status(team_id, true)
            .await
            .map_err(GetTeamSubscriptionError::Team)?;

        // The owner's subscription billed only the owner, but the team now
        // pays for everyone already on it. The joining member's own join
        // bills their seat.
        let _billing = self.customer_repository.lock_team_billing(team_id).await?;
        let billed = self
            .bill_every_member_locked::<GetTeamSubscriptionError>(
                team_id,
                &subscription_id,
                joining,
            )
            .await?;
        for member in &billed {
            self.stamp_seat_roles(member, &team_member_roles_to_add(member.plan))
                .await?;
        }

        tracing::Span::current().record("outcome", "linked");
        Ok(true)
    }

    /// Whether the user's Stripe customer still has an active or trialing
    /// subscription.
    async fn has_live_subscription(&self, user_id: &MacroUserIdStr<'_>) -> Result<bool, TeamError> {
        let Some(customer_id) = self.team_repository.get_stripe_customer_id(user_id).await? else {
            return Ok(false);
        };
        let live = self
            .customer_repository
            .get_subscription_id_for_customer(&customer_id)
            .await
            .map_err(|error| TeamError::StorageLayerError(error.into()))?;
        Ok(live.is_some())
    }

    /// The plan a member joining a paying team is billed at: the plan their
    /// membership records, raised to the cheapest plan sold at the
    /// subscription's interval and recorded. Premium is sold monthly only, so
    /// a member joining an annual team starts on Business.
    async fn joining_seat_plan(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
        subscription_id: &stripe::SubscriptionId,
        plan: SeatPlan,
    ) -> Result<SeatPlan, JoinTeamError> {
        let cadence = self
            .customer_repository
            .subscription_terms(subscription_id)
            .await?
            .interval;
        let cheapest = SeatPlan::cheapest_at(cadence);
        if plan >= cheapest {
            return Ok(plan);
        }
        self.team_repository
            .patch_team_member_plan(team_id, user_id, cheapest)
            .await?;
        Ok(cheapest)
    }

    /// Best-effort rollback of a direct team add (from
    /// `try_join_team_by_domain`): removes the membership again and undoes
    /// the team seat count bump. Failures are logged and swallowed, like
    /// the other join rollbacks.
    async fn rollback_add_user_to_team(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
        failed_step: &str,
    ) {
        self.team_repository
            .remove_user_from_team(team_id, user_id)
            .await
            .inspect_err(|rollback_err| {
                tracing::error!(
                    error = ?rollback_err,
                    %team_id,
                    %user_id,
                    "unable to rollback auto-joined team member after {failed_step} failed"
                );
            })
            .ok();
    }

    /// The inviter's display name for invite emails. The email falls back to the
    /// inviter's address, so a failed lookup is logged rather than failing the invite.
    async fn inviter_name(&self, inviter: &MacroUserIdStr<'_>) -> Option<String> {
        self.team_repository
            .get_user_display_name(inviter)
            .await
            .inspect_err(|e| tracing::warn!(error=?e, "unable to look up the inviter's name"))
            .ok()
            .flatten()
    }

    /// Sends an invite notification for a team invite
    #[tracing::instrument(skip(self), err)]
    async fn send_invite_notification(
        &self,
        recipient_id: MacroUserIdStr<'_>,
        team_invite_id: uuid::Uuid,
        notification: InviteToTeamMetadata,
    ) -> anyhow::Result<()> {
        let request = SendNotificationRequestBuilder {
            notification_entity: EntityType::Team.with_entity_string(team_invite_id.to_string()),
            secondary_notification_entity: None,
            sender_id: Some(notification.invited_by.clone()),
            notification,
            recipient_ids: HashSet::from([recipient_id]),
        }
        .into_request()
        .with_email()
        .with_conn_gateway();

        self.notification_ingress
            .send_notification(request)
            .await
            .map_err(|e| anyhow::anyhow!("failed to send notification: {}", e))?;

        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
enum GetTeamSubscriptionError {
    #[error(transparent)]
    Team(#[from] TeamError),
    #[error(transparent)]
    Customer(#[from] CustomerError),
    #[error(transparent)]
    Storage(#[from] anyhow::Error),
    #[error(transparent)]
    Roles(#[from] UserRolesAndPermissionsError),
}

impl GetTeamSubscriptionError {
    fn into_invite_users_to_team_error(self) -> InviteUsersToTeamError {
        match self {
            Self::Team(e) => InviteUsersToTeamError::TeamError(e),
            Self::Customer(e) => InviteUsersToTeamError::CustomerError(e),
            Self::Storage(e) => InviteUsersToTeamError::StorageLayerError(e),
            Self::Roles(e) => InviteUsersToTeamError::StorageLayerError(e.into()),
        }
    }

    fn into_join_team_error(self) -> JoinTeamError {
        match self {
            Self::Team(e) => JoinTeamError::TeamError(e),
            Self::Customer(e) => JoinTeamError::CustomerError(e),
            Self::Storage(e) => JoinTeamError::StorageLayerError(e),
            Self::Roles(e) => JoinTeamError::AddRolesToUserError(e),
        }
    }
}

impl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC> TeamMembersService
    for TeamServiceImpl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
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
    EB: MacroEventBroker + Clone,
    OSR: OpenSeatRelease,
    OEC: OwnedEntityCleanup,
{
    #[tracing::instrument(skip(self), err)]
    async fn list_team_members(
        &self,
        entity_access_receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<TeamMembers, TeamError> {
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();

        let members = self.team_repository.get_team_by_id(&team_id).await?.members;
        let invited = self.team_repository.get_team_invites(&team_id).await?;

        Ok(TeamMembers { members, invited })
    }
}

impl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC> TeamService
    for TeamServiceImpl<TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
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
    EB: MacroEventBroker + Clone,
    OSR: OpenSeatRelease,
    OEC: OwnedEntityCleanup,
{
    #[tracing::instrument(skip(self), err)]
    async fn create_team(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team_name: &str,
        subscription_id: Option<&stripe::SubscriptionId>,
        allow_domain_join: bool,
    ) -> Result<Team, CreateTeamError> {
        // CRM records are available immediately. Email backfill is requested
        // separately when each member explicitly consents to their mailbox.
        let team_slug = team_slug_from_name(team_name);
        // The owner's seat is already billed on their personal subscription;
        // the tier role the Stripe webhook stamped says at which plan.
        let owner_plan = SeatPlan::from_roles(
            &self
                .user_roles_and_permissions_service
                .get_user_roles(user_id)
                .await
                .map_err(|e| CreateTeamError::StorageLayerError(e.into()))?,
        );
        // Colleagues who sign up with the owner's work domain join the team
        // automatically unless the owner opted out. Owners can change it in
        // settings.
        let owner_email = user_id.email_part().lowercase();
        let auto_join_domain = (allow_domain_join
            && !is_generic_email_domain(owner_email.domain_part()))
        .then(|| owner_email.domain_part().to_owned());
        let team = self
            .team_repository
            .create_team(
                user_id,
                team_name,
                &team_slug,
                subscription_id,
                owner_plan,
                auto_join_domain.as_deref(),
            )
            .await?;
        let owner_id = user_id.clone().into_owned();
        self.channel_service
            .create_channel(
                Sender::new_from_user(owner_id.clone()),
                None,
                CreateChannelRequest {
                    name: Some(team.name().to_owned()),
                    channel_type: ChannelType::Team,
                    team_id: Some(*team.id()),
                    auto_join_team: true,
                    participants: HashSet::from([owner_id]),
                },
            )
            .await
            .map_err(|error| CreateTeamError::StorageLayerError(error.into()))?;

        if let Some(subscription_id) = subscription_id {
            self.customer_repository
                .convert_subscription_to_team(subscription_id, team.id(), user_id)
                .await
                .map_err(|e| CreateTeamError::StorageLayerError(e.into()))?;
        }
        self.team_repository
            .move_github_app_installation_to_team_if_exists(user_id, team.id())
            .await?;

        self.track_team_analytics_event(TeamAnalyticsEvent::TeamCreated {
            team_id: *team.id(),
            owner_id: user_id.clone().into_owned(),
            team_name: team.name().to_owned(),
        })
        .await;
        self.publish_team_event(&TeamMacroEvent::created(TeamCreatedMetadata {
            team_id: *team.id(),
            name: team.name().to_owned(),
            slug: team.slug().to_owned(),
            owner: user_id.clone().into_owned(),
            enterprise: team.enterprise(),
            paid: subscription_id.is_some(),
            auto_join_domain,
        }));

        Ok(team)
    }

    #[tracing::instrument(skip(self), err)]
    async fn is_user_premium(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<stripe::SubscriptionId>, TeamError> {
        let Some(customer_id) = self.team_repository.get_stripe_customer_id(user_id).await? else {
            return Ok(None);
        };

        self.customer_repository
            .get_subscription_id_for_customer(&customer_id)
            .await
            .map_err(|e| TeamError::StorageLayerError(e.into()))
    }

    #[tracing::instrument(skip(self), fields(invitee_plan = tracing::field::Empty), err)]
    async fn invite_users_to_team(
        &self,
        entity_access_receipt: EntityAccessReceipt<MemberTeamRole>,
        invites: non_empty::NonEmpty<&[Email<Lowercase<'_>>]>,
        is_agent: bool,
    ) -> Result<Vec<TeamInvite<'_>>, InviteUsersToTeamError> {
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();

        let enterprise = self
            .team_repository
            .get_team_enterprise_status(&team_id)
            .await?;

        // The invite email promises this plan, so it follows `join_team`: a
        // joining member gets a Pro seat from an enterprise team or one with a
        // subscription, and keeps their own plan on a free team.
        let invitee_plan = if enterprise {
            InviteePlan::Premium
        } else {
            let in_good_standing = self
                .team_repository
                .get_team_payment_status(&team_id)
                .await?;
            let subscription_id = self
                .team_repository
                .get_team_subscription_id(&team_id)
                .await?;
            match (in_good_standing, subscription_id) {
                (true, Some(_)) => InviteePlan::Premium,
                (true, None) => InviteePlan::Free,
                // If the team has a subscription id and they are set to not paying continue to error
                (false, Some(_)) => {
                    return Err(InviteUsersToTeamError::TeamError(TeamError::TeamNotPaying));
                }
                (false, None) => {
                    let linked = self
                        .backfill_legacy_team_subscription(&team_id, None)
                        .await
                        .map_err(GetTeamSubscriptionError::into_invite_users_to_team_error)?;
                    if linked {
                        InviteePlan::Premium
                    } else {
                        InviteePlan::Free
                    }
                }
            }
        };
        tracing::Span::current().record("invitee_plan", tracing::field::debug(invitee_plan));

        let invited_by = entity_access_receipt
            .get_authenticated_user()
            .map_err(|e| InviteUsersToTeamError::TeamError(TeamError::AccessError(e)))?;

        // Inviting is member-level by default; when the team has turned
        // `allow_non_admin_invites` off, only admins/owners may invite.
        if !self
            .team_repository
            .get_team_allow_non_admin_invites(&team_id)
            .await?
        {
            let role = self
                .team_repository
                .get_team_role(&team_id, invited_by)
                .await?;
            if !matches!(role, Some(TeamRole::Admin | TeamRole::Owner)) {
                return Err(InviteUsersToTeamError::NonAdminInvitesDisabled);
            }
        }

        // Membership is not capped by plan or team size. Existing invite
        // permissions still apply; billing and entitlements are handled on join.
        let new_invites = self
            .team_repository
            .get_new_invites(&team_id, invites.clone())
            .await?;

        // Every new invite sends an email, so a team cannot be used to mail
        // strangers in bulk. Enterprise teams onboard many people at once.
        if !enterprise && !new_invites.is_empty() {
            let day_ago = chrono::Utc::now() - chrono::Duration::days(1);
            let invited_today = self
                .team_repository
                .get_team_invites(&team_id)
                .await?
                .iter()
                .filter(|invite| invite.created_at > day_ago)
                .count();
            if invited_today + new_invites.len() > MAX_TEAM_INVITES_PER_DAY {
                return Err(InviteUsersToTeamError::TooManyEmails);
            }
        }

        let new_invite_emails: HashSet<String> = new_invites
            .iter()
            .map(|email| email.as_ref().to_owned())
            .collect();

        let invited = self
            .team_repository
            .invite_users_to_team(&team_id, invited_by, invites, is_agent)
            .await?;

        let team_name = if invited.is_empty() {
            None
        } else {
            self.team_repository.get_team_name(&team_id).await.ok()
        };

        // Send notifications for new invites
        if !invited.is_empty()
            && let Some(team_name) = team_name.clone()
        {
            let invited_by_owned = invited_by.clone().into_owned();
            let inviter_name = self.inviter_name(invited_by).await;
            let mut sent_invite_ids = Vec::new();
            for invite in &invited {
                if self
                    .send_invite_notification(
                        MacroUserIdStr::try_from_email(invite.email.as_ref())
                            .expect("this cannot fail"),
                        invite.team_invite_id,
                        InviteToTeamMetadata {
                            team_id,
                            team_invite_id: invite.team_invite_id,
                            invited_by: invited_by_owned.clone(),
                            team_name: team_name.clone(),
                            role: None,
                            sender_profile_picture_url: None,
                            invitee_plan,
                            reminder: false,
                            is_agent: invite.is_agent,
                            inviter_name: inviter_name.clone(),
                        },
                    )
                    .await
                    .inspect_err(
                        |e| tracing::error!(error=?e, "unable to send invite notification"),
                    )
                    .is_ok()
                {
                    sent_invite_ids.push(invite.team_invite_id);
                }
            }
            if !sent_invite_ids.is_empty() {
                self.team_repository
                    .mark_invites_sent(&sent_invite_ids)
                    .await
                    .inspect_err(|e| tracing::error!(error=?e, "unable to mark invites as sent"))
                    .ok();
            }
        }

        for invite in &invited {
            if !new_invite_emails.contains(invite.email.as_ref()) {
                continue;
            }

            self.track_team_analytics_event(TeamAnalyticsEvent::TeamInvited {
                team_id,
                team_invite_id: invite.team_invite_id,
                inviter_id: invited_by.clone().into_owned(),
                team_name: team_name.clone(),
            })
            .await;
            self.publish_team_event(&TeamMacroEvent::invite_created(TeamInviteCreatedMetadata {
                team_id,
                invite_id: invite.team_invite_id,
                email: invite.email.as_ref().to_owned(),
                invited_by: invited_by.clone().into_owned(),
                team_name: team_name.clone(),
            }));
        }

        Ok(invited)
    }

    #[tracing::instrument(skip(self, entity_access_receipt, user_id), fields(team_id = %entity_access_receipt.entity().entity_id), err)]
    async fn remove_user_from_team(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), RemoveUserFromTeamError> {
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();
        let removed_by_id = entity_access_receipt
            .get_authenticated_user()
            .map_err(|e| RemoveUserFromTeamError::TeamError(TeamError::AccessError(e)))?
            .clone()
            .into_owned();

        // Only agent teammates hold an included seat.
        if self
            .team_repository
            .is_seat_included(&team_id, user_id)
            .await?
        {
            return Err(RemoveUserFromTeamError::AgentTeammate);
        }

        self.remove_member(team_id, user_id, removed_by_id).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn remove_team_agent(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), RemoveUserFromTeamError> {
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();
        let removed_by_id = entity_access_receipt
            .get_authenticated_user()
            .map_err(|e| RemoveUserFromTeamError::TeamError(TeamError::AccessError(e)))?
            .clone()
            .into_owned();

        self.remove_member(team_id, agent_user_id, removed_by_id)
            .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn take_back_team_agent(
        &self,
        team_id: uuid::Uuid,
        agent_user_id: &MacroUserIdStr<'_>,
        removed_by: MacroUserIdStr<'static>,
    ) -> Result<(), RemoveUserFromTeamError> {
        self.remove_member(team_id, agent_user_id, removed_by).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn reject_invitation(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team_invite_id: &uuid::Uuid,
    ) -> Result<(), RemoveTeamInviteError> {
        let team_invite = self
            .team_repository
            .get_team_invite_by_id(team_invite_id)
            .await?;

        if team_invite.email.as_ref() != user_id.email_part().as_ref() {
            return Err(RemoveTeamInviteError::UserNotInTeam);
        }

        self.team_repository
            .delete_team_invite(&team_invite.team_id, team_invite_id)
            .await?;

        self.publish_team_event(&TeamMacroEvent::invite_rejected(
            TeamInviteRejectedMetadata {
                team_id: team_invite.team_id,
                invite_id: team_invite.team_invite_id,
                email: team_invite.email.as_ref().to_owned(),
                actor_user_id: user_id.clone().into_owned(),
            },
        ));

        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn delete_team_invite(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        team_invite_id: &uuid::Uuid,
    ) -> Result<(), RemoveTeamInviteError> {
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();
        let actor_user_id = entity_access_receipt
            .get_authenticated_user()
            .map_err(|error| RemoveTeamInviteError::TeamError(TeamError::AccessError(error)))?
            .clone()
            .into_owned();
        let team_invite = self
            .team_repository
            .get_team_invite_by_id(team_invite_id)
            .await?;

        self.team_repository
            .delete_team_invite(&team_id, team_invite_id)
            .await?;

        self.publish_team_event(&TeamMacroEvent::invite_revoked(TeamInviteRevokedMetadata {
            team_id,
            invite_id: team_invite.team_invite_id,
            email: team_invite.email.as_ref().to_owned(),
            actor_user_id,
        }));

        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn delete_team(
        &self,
        entity_access_receipt: EntityAccessReceipt<OwnerTeamRole>,
    ) -> Result<(), DeleteTeamError> {
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();
        let actor_user_id = entity_access_receipt
            .get_authenticated_user()
            .map_err(|error| DeleteTeamError::TeamError(TeamError::AccessError(error)))?
            .clone()
            .into_owned();

        self.delete_team_as(team_id, actor_user_id).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn remove_user_from_all_teams(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), RemoveUserFromAllTeamsError> {
        let teams = self.team_repository.get_user_teams(user_id).await?;
        for team in teams {
            let team_id = *team.id();
            if team.owner_id() == user_id.as_ref() {
                self.delete_team_as(team_id, user_id.clone().into_owned())
                    .await?;
            } else {
                match self
                    .remove_member(team_id, user_id, user_id.clone().into_owned())
                    .await
                {
                    // The goal is that the user is off the team, so a
                    // membership that vanished between the lookup and the
                    // removal is already done.
                    Ok(()) | Err(RemoveUserFromTeamError::UserNotInTeam) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn join_team(
        &self,
        team_invite_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<TeamMember<'_>, JoinTeamError> {
        // This will fail if the user is already in another team
        let accepted_invite = self
            .team_repository
            .accept_team_invite(team_invite_id, user_id)
            .await
            .map_err(JoinTeamError::TeamError)?;

        let mut team_member = accepted_invite.member.clone();
        let enterprise = match self
            .team_repository
            .get_team_enterprise_status(&team_member.team_id)
            .await
        {
            Ok(enterprise) => enterprise,
            Err(error) => {
                self.team_repository
                    .rollback_accept_team_invite(&accepted_invite)
                    .await
                    .inspect_err(|rollback_err| {
                        tracing::error!(
                            error=?rollback_err,
                            "unable to rollback accepted team invite after getting enterprise status failed"
                        );
                    })
                    .ok();
                return Err(JoinTeamError::TeamError(error));
            }
        };

        let subscription_id = if enterprise {
            None
        } else {
            let team_payment_status = match self
                .team_repository
                .get_team_payment_status(&team_member.team_id)
                .await
            {
                Ok(team_payment_status) => team_payment_status,
                Err(error) => {
                    self.team_repository
                        .rollback_accept_team_invite(&accepted_invite)
                        .await
                        .inspect_err(|rollback_err| {
                            tracing::error!(
                                error=?rollback_err,
                                "unable to rollback accepted team invite after getting team payment status failed"
                            );
                        })
                        .ok();
                    return Err(JoinTeamError::TeamError(error));
                }
            };

            if !team_payment_status {
                // If the team has a subscription id and they are set to not paying continue to error
                let team_subscription_id = match self
                    .team_repository
                    .get_team_subscription_id(&accepted_invite.member.team_id)
                    .await
                {
                    Ok(team_subscription_id) => team_subscription_id,
                    Err(error) => {
                        self.team_repository
                            .rollback_accept_team_invite(&accepted_invite)
                            .await
                            .inspect_err(|rollback_err| {
                                tracing::error!(
                                    error=?rollback_err,
                                    "unable to rollback accepted team invite after getting team subscription failed"
                                );
                            })
                            .ok();
                        return Err(JoinTeamError::TeamError(error));
                    }
                };

                if team_subscription_id.is_some() {
                    self.team_repository
                        .rollback_accept_team_invite(&accepted_invite)
                        .await
                        .inspect_err(|rollback_err| {
                            tracing::error!(
                                error=?rollback_err,
                                "unable to rollback accepted team invite after getting team subscription failed"
                            );
                        })
                        .ok();
                    return Err(JoinTeamError::TeamError(TeamError::TeamNotPaying));
                }

                if let Err(e) = self
                    .backfill_legacy_team_subscription(
                        &accepted_invite.member.team_id,
                        Some(user_id),
                    )
                    .await
                {
                    self.team_repository
                        .rollback_accept_team_invite(&accepted_invite)
                        .await
                        .inspect_err(|rollback_err| {
                            tracing::error!(
                                error=?rollback_err,
                                "unable to rollback accepted team invite after backfilling team subscription failed"
                            );
                        })
                        .ok();
                    return Err(e.into_join_team_error());
                }
            }

            let team_subscription_id = match self
                .team_repository
                .get_team_subscription_id(&team_member.team_id)
                .await
            {
                Ok(team_subscription_id) => team_subscription_id,
                Err(error) => {
                    self.team_repository
                        .rollback_accept_team_invite(&accepted_invite)
                        .await
                        .inspect_err(|rollback_err| {
                            tracing::error!(
                                error=?rollback_err,
                                "unable to rollback accepted team invite after getting team subscription failed"
                            );
                        })
                        .ok();
                    return Err(JoinTeamError::TeamError(error));
                }
            };

            match team_subscription_id {
                // Free membership never creates a paid seat or grants premium roles.
                None => None,
                Some(subscription_id) => {
                    match self
                        .joining_seat_plan(
                            &team_member.team_id,
                            user_id,
                            &subscription_id,
                            team_member.plan,
                        )
                        .await
                    {
                        Ok(plan) => team_member.plan = plan,
                        Err(e) => {
                            self.team_repository
                                .rollback_accept_team_invite(&accepted_invite)
                                .await
                                .inspect_err(|rollback_err| {
                                    tracing::error!(
                                        error=?rollback_err,
                                        "unable to rollback accepted team invite after choosing the seat plan failed"
                                    );
                                })
                                .ok();
                            return Err(e);
                        }
                    }
                    if let Err(e) = self
                        .customer_repository
                        .increment_seat_count(&subscription_id, team_member.plan, 1)
                        .await
                    {
                        self.team_repository
                            .rollback_accept_team_invite(&accepted_invite)
                            .await
                            .inspect_err(|rollback_err| {
                                tracing::error!(
                                    error=?rollback_err,
                                    "unable to rollback accepted team invite after incrementing seat count failed"
                                );
                            })
                            .ok();
                        return Err(JoinTeamError::CustomerError(e));
                    }

                    Some(subscription_id)
                }
            }
        };

        // Premium roles come with a paid or enterprise team; free-team
        // members keep their existing (free) entitlements.
        let grants_premium = enterprise || subscription_id.is_some();
        let roles_to_add = team_member_roles_to_add(team_member.plan);

        if grants_premium {
            // subscribe the user to professional features from the TeamSubscriber role and the role associated with their tier
            let roles = non_empty::NonEmpty::new(roles_to_add.as_slice()).unwrap();

            if let Err(e) = self
                .user_roles_and_permissions_service
                .dangerous_upsert_roles_for_user(user_id, roles)
                .await
            {
                if let Some(subscription_id) = subscription_id.as_ref() {
                    self.customer_repository
                        .decrement_seat_count(subscription_id, team_member.plan, 1)
                        .await
                        .inspect_err(|rollback_err| {
                            tracing::error!(
                                error=?rollback_err,
                                "unable to rollback customer seat count after adding team member roles failed"
                            );
                        })
                        .ok();
                }
                self.team_repository
                    .rollback_accept_team_invite(&accepted_invite)
                    .await
                    .inspect_err(|rollback_err| {
                        tracing::error!(
                            error=?rollback_err,
                            "unable to rollback accepted team invite after adding team member roles failed"
                        );
                    })
                    .ok();
                return Err(JoinTeamError::AddRolesToUserError(e));
            }
        }

        if let Err(e) = self
            .channel_service
            .auto_join_by_team_id(&team_member.team_id, user_id)
            .await
        {
            if grants_premium {
                let roles = non_empty::NonEmpty::new(roles_to_add.as_slice()).unwrap();
                self.user_roles_and_permissions_service
                    .dangerous_remove_roles_from_user(user_id, &roles)
                    .await
                    .inspect_err(|rollback_err| {
                        tracing::error!(
                            error=?rollback_err,
                            "unable to rollback team member roles after adding team member to channels failed"
                        );
                    })
                    .ok();
            }
            if let Some(subscription_id) = subscription_id.as_ref() {
                self.customer_repository
                    .decrement_seat_count(subscription_id, team_member.plan, 1)
                    .await
                    .inspect_err(|rollback_err| {
                        tracing::error!(
                            error=?rollback_err,
                            "unable to rollback customer seat count after adding team member to channels failed"
                        );
                    })
                    .ok();
            }
            self.team_repository
                .rollback_accept_team_invite(&accepted_invite)
                .await
                .inspect_err(|rollback_err| {
                    tracing::error!(
                        error=?rollback_err,
                        "unable to rollback accepted team invite after adding team member to channels failed"
                    );
                })
                .ok();
            return Err(JoinTeamError::TeamError(channel_error_to_team_error(e)));
        }

        // Best-effort: ask the email service to seed CRM tables from this
        // user's historical sent mail. Log and swallow failures - the join
        // is already committed and the email-service consumer is idempotent,
        // so a missed enqueue can be retried (or covered by per-message CRM
        // fan-out) without leaving the system in an inconsistent state.
        if let Err(e) = self
            .crm_enqueuer
            .enqueue_populate_crm_for_user(user_id)
            .await
        {
            tracing::error!(
                error = ?e,
                team_id = %team_member.team_id,
                macro_id = %user_id,
                "Failed to enqueue PopulateCrmForUser after join_team; CRM tables will not be seeded from sent-mail history (per-message fan-out will still cover future sends)"
            );
        }

        let teammate_ids = self
            .teammate_ids_except(&team_member.team_id, user_id)
            .await;
        self.enqueue_joining_user_contacts(user_id, &teammate_ids)
            .await;
        self.send_teammates_changed(&team_member.team_id, user_id, &teammate_ids)
            .await;

        self.reward_inviter(
            &accepted_invite.invite.invited_by,
            user_id,
            format!("team-invite:{}", accepted_invite.invite.id),
        )
        .await;

        self.track_team_analytics_event(TeamAnalyticsEvent::TeamJoined {
            team_id: team_member.team_id,
            team_invite_id: accepted_invite.invite.id,
            member_id: team_member.user_id.clone().into_owned(),
            role: team_member.role,
        })
        .await;
        self.publish_team_event(&TeamMacroEvent::member_joined(TeamMemberJoinedMetadata {
            team_id: team_member.team_id,
            member_id: team_member.user_id.clone().into_owned(),
            teammate_ids,
            role: team_member.role,
            join_method: TeamJoinMethod::InviteAccepted {
                invite_id: accepted_invite.invite.id,
                invited_by: accepted_invite.invite.invited_by,
            },
        }));

        Ok(team_member)
    }

    #[tracing::instrument(skip(self), fields(owner_personal_role = tracing::field::Empty), err)]
    async fn revoke_permissions_for_team_members(
        &self,
        team_id: &uuid::Uuid,
    ) -> Result<(), RevokePermissionsForTeamMembersError> {
        // Revocation must not race a renewed seat's tier-role update.
        let _billing = self
            .customer_repository
            .lock_team_billing(team_id)
            .await
            .map_err(|error| TeamError::StorageLayerError(error.into()))?;
        // Plan changes must see the failed payment before revoked roles can
        // become observable, including while the webhook finishes other work.
        self.team_repository
            .update_team_payment_status(team_id, false)
            .await?;
        let members = self.team_repository.get_team_members(team_id).await?;

        for member in members {
            let roles_to_remove = team_member_roles_to_remove();

            self.user_roles_and_permissions_service
                .dangerous_remove_roles_from_user(
                    &member.user_id,
                    &non_empty::NonEmpty::new(roles_to_remove.as_slice()).unwrap(),
                )
                .await
                .map_err(RevokePermissionsForTeamMembersError::RemoveRolesFromUserError)?;
        }

        // Creating or linking a team moves the owner's personal subscription
        // onto the team, so the personal Pro role it granted lapses with the
        // team. Keep it while any subscription on their customer is live:
        // another one pays for it, or this team's is live again and the lapse
        // event arrived late.
        let owner = self.team_repository.get_team_owner(team_id).await?;
        if self.has_live_subscription(&owner).await? {
            tracing::Span::current().record("owner_personal_role", "kept");
            return Ok(());
        }
        self.user_roles_and_permissions_service
            .dangerous_remove_roles_from_user(
                &owner,
                &non_empty::NonEmpty::new([RoleId::ProfessionalSubscriber].as_slice()).unwrap(),
            )
            .await
            .map_err(RevokePermissionsForTeamMembersError::RemoveRolesFromUserError)?;
        tracing::Span::current().record("owner_personal_role", "removed");

        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn restore_permissions_for_team_members(
        &self,
        team_id: &uuid::Uuid,
        started: Option<SubscriptionStart>,
    ) -> Result<(), RestorePermissionsForTeamMembersError> {
        let _billing = self.customer_repository.lock_team_billing(team_id).await?;
        self.reconcile_team_billing_locked(
            team_id,
            started,
            TeamBillingRoleUpdate::RestorePermissions,
        )
        .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn team_bills_per_seat(&self, team_id: &uuid::Uuid) -> Result<bool, TeamError> {
        if self
            .team_repository
            .get_team_enterprise_status(team_id)
            .await?
        {
            return Ok(true);
        }
        let paying = self
            .team_repository
            .get_team_payment_status(team_id)
            .await?;
        let subscribed = self
            .team_repository
            .get_team_subscription_id(team_id)
            .await?
            .is_some();
        Ok(paying && subscribed)
    }

    #[tracing::instrument(skip(self), fields(seats = tracing::field::Empty), err)]
    async fn billable_seat_count(&self, team_id: &uuid::Uuid) -> Result<u64, TeamError> {
        let members = self
            .team_repository
            .get_billable_team_members(team_id)
            .await?
            .len();
        let seats =
            u64::try_from(members).map_err(|error| TeamError::StorageLayerError(error.into()))?;
        tracing::Span::current().record("seats", seats);
        Ok(seats)
    }

    #[tracing::instrument(skip(self), err)]
    async fn set_team_member_plan(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        user_id: &MacroUserIdStr<'_>,
        plan: SeatPlan,
    ) -> Result<TeamMember<'static>, SetTeamMemberPlanError> {
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();
        // Serialize the whole use case with renewal reconciliation across replicas.
        let _billing = self.customer_repository.lock_team_billing(&team_id).await?;
        let changed_by = entity_access_receipt
            .get_authenticated_user()
            .map_err(|e| SetTeamMemberPlanError::TeamError(TeamError::AccessError(e)))?
            .clone()
            .into_owned();

        let mut member = self
            .team_repository
            .get_team_member(&team_id, user_id)
            .await?
            .into_owned();
        if self
            .team_repository
            .is_seat_included(&team_id, user_id)
            .await?
        {
            return Err(SetTeamMemberPlanError::SeatIncluded);
        }
        if !SeatPlan::PURCHASABLE.contains(&plan) {
            return Err(CustomerError::PlanUnavailable(plan).into());
        }

        // Seat plans only mean something on a team that is billed per seat:
        // paying teams move the seat on Stripe, enterprise teams (billed out
        // of band) only record it and re-stamp the tier role.
        let enterprise = self
            .team_repository
            .get_team_enterprise_status(&team_id)
            .await?;
        let subscription_id = if enterprise {
            None
        } else {
            let paying = self
                .team_repository
                .get_team_payment_status(&team_id)
                .await?;
            let subscription_id = self
                .team_repository
                .get_team_subscription_id(&team_id)
                .await?;
            match subscription_id {
                Some(subscription_id) if paying => Some(subscription_id),
                _ => return Err(SetTeamMemberPlanError::TeamNotPaying),
            }
        };

        // A request can race renewal's webhook. Reconcile the provider's
        // effective phase before comparing against the stored member plan.
        if let Some(subscription) = subscription_id.as_ref() {
            let renewed = self
                .customer_repository
                .renewed_seat_plans(subscription)
                .await?;
            if !renewed.is_empty() {
                self.reconcile_team_billing_locked(
                    &team_id,
                    None,
                    TeamBillingRoleUpdate::PreservePermissions,
                )
                .await
                .map_err(|error| SetTeamMemberPlanError::UsageReset(Box::new(error)))?;
                member = self
                    .team_repository
                    .get_team_member(&team_id, user_id)
                    .await?
                    .into_owned();
            }
        }

        if let Some(subscription) = subscription_id.as_ref() {
            if member.plan == plan {
                self.customer_repository
                    .schedule_seat_plan(subscription, user_id, None)
                    .await?;
                return Ok(member);
            }
            // A cheaper plan takes effect at renewal; the seat keeps what it
            // paid for until then.
            if plan < member.plan {
                let downgrade = SeatDowngrade {
                    from: member.plan,
                    to: plan,
                };
                self.customer_repository
                    .schedule_seat_plan(subscription, user_id, Some(downgrade))
                    .await?;
                return Ok(member);
            }
            self.customer_repository
                .schedule_seat_plan(subscription, user_id, None)
                .await?;
        } else if member.plan == plan {
            return Ok(member);
        }

        let changed_at = chrono::Utc::now();
        if let Some(subscription_id) = subscription_id.as_ref() {
            self.customer_repository
                .move_seat(subscription_id, member.plan, plan)
                .await?;
        }

        if let Err(e) = self
            .team_repository
            .patch_team_member_plan(&team_id, user_id, plan)
            .await
        {
            if let Some(subscription_id) = subscription_id.as_ref() {
                self.customer_repository
                    .move_seat(subscription_id, plan, member.plan)
                    .await
                    .inspect_err(|rollback_err| {
                        tracing::error!(
                            error=?rollback_err,
                            "unable to rollback seat move after recording the member plan failed"
                        );
                    })
                    .ok();
            }
            return Err(e.into());
        }

        // Swap the tier role so the paid-model permission and the AI
        // allowance follow the seat.
        let roles_to_add = team_member_roles_to_add(plan);
        let stale_tier_roles = plan.other_tier_roles();
        let plan_result = async {
            self.user_roles_and_permissions_service
                .dangerous_upsert_roles_for_user(
                    user_id,
                    non_empty::NonEmpty::new(roles_to_add.as_slice()).unwrap(),
                )
                .await?;
            if let Ok(stale_tier_roles) = non_empty::NonEmpty::new(stale_tier_roles.as_slice()) {
                self.user_roles_and_permissions_service
                    .dangerous_remove_roles_from_user(user_id, &stale_tier_roles)
                    .await?;
            }
            if !enterprise {
                self.open_seat_release
                    .change_plan(
                        user_id,
                        SeatPlanChange {
                            from: Some(member.plan),
                            to: plan,
                            at: changed_at,
                            period: None,
                        },
                    )
                    .await
                    .map_err(|error| SetTeamMemberPlanError::UsageReset(Box::new(error)))?;
            }
            Ok::<(), SetTeamMemberPlanError>(())
        }
        .await;
        if let Err(e) = plan_result {
            // The plan and billing update are one use case. Restore permissions
            // as well as the recorded/Stripe plan if any step fails.
            let original_roles = team_member_roles_to_add(member.plan);
            self.user_roles_and_permissions_service
                .dangerous_upsert_roles_for_user(
                    user_id,
                    non_empty::NonEmpty::new(original_roles.as_slice()).unwrap(),
                )
                .await
                .inspect_err(|error| {
                    tracing::error!(?error, "unable to restore original seat roles")
                })
                .ok();
            let stale_roles = member.plan.other_tier_roles();
            if let Ok(stale_roles) = non_empty::NonEmpty::new(stale_roles.as_slice()) {
                self.user_roles_and_permissions_service
                    .dangerous_remove_roles_from_user(user_id, &stale_roles)
                    .await
                    .inspect_err(|error| {
                        tracing::error!(?error, "unable to remove rolled-back seat roles")
                    })
                    .ok();
            }
            self.team_repository
                .patch_team_member_plan(&team_id, user_id, member.plan)
                .await
                .inspect_err(|rollback_err| {
                    tracing::error!(
                        error=?rollback_err,
                        "unable to rollback member plan after updating tier roles failed"
                    );
                })
                .ok();
            if let Some(subscription_id) = subscription_id.as_ref() {
                self.customer_repository
                    .move_seat(subscription_id, plan, member.plan)
                    .await
                    .inspect_err(|rollback_err| {
                        tracing::error!(
                            error=?rollback_err,
                            "unable to rollback seat move after updating tier roles failed"
                        );
                    })
                    .ok();
            }
            return Err(e);
        }

        tracing::info!(
            %team_id,
            member = %user_id,
            %changed_by,
            from = %member.plan,
            to = %plan,
            "moved team member seat plan"
        );

        Ok(TeamMember { plan, ..member })
    }

    #[tracing::instrument(skip(self), err)]
    async fn team_subscription_id(
        &self,
        team_id: &uuid::Uuid,
    ) -> Result<Option<stripe::SubscriptionId>, TeamError> {
        self.team_repository.get_team_subscription_id(team_id).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn patch_team_subscription_id(
        &self,
        team_id: &uuid::Uuid,
        subscription_id: &stripe::SubscriptionId,
    ) -> Result<(), TeamError> {
        self.team_repository
            .update_team_subscription(team_id, subscription_id)
            .await?;

        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn patch_team_payment_status(
        &self,
        team_id: &uuid::Uuid,
        paying: bool,
    ) -> Result<(), TeamError> {
        self.team_repository
            .update_team_payment_status(team_id, paying)
            .await?;

        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_team(
        &self,
        entity_access_receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<TeamWithMembers, TeamError> {
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();
        let mut team = self.team_repository.get_team_by_id(&team_id).await?;
        team.scheduled_seat_plans = Some(HashMap::new());
        if !entity_access_receipt
            .entity_permission()
            .satisfies::<AdminTeamRole>()
            || team.team.enterprise()
        {
            return Ok(team);
        }

        // Billing-provider availability must not prevent viewing team membership.
        let pending: anyhow::Result<_> = async {
            if !self
                .team_repository
                .get_team_payment_status(&team_id)
                .await?
            {
                return Ok(HashMap::new());
            }
            let Some(subscription) = self
                .team_repository
                .get_team_subscription_id(&team_id)
                .await?
            else {
                return Ok(HashMap::new());
            };
            let mut changes = self
                .customer_repository
                .pending_seat_plans(&subscription)
                .await?;
            changes.retain(|user, _| {
                team.members
                    .iter()
                    .any(|member| member.user_id.as_ref() == user)
            });
            Ok(changes)
        }
        .await;
        match pending {
            Ok(changes) => team.scheduled_seat_plans = Some(changes),
            Err(error) => {
                team.scheduled_seat_plans = None;
                tracing::warn!(?error, %team_id, "unable to read pending team seat changes")
            }
        }
        Ok(team)
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_user_teams(&self, user_id: &MacroUserIdStr<'_>) -> Result<Vec<Team>, TeamError> {
        self.team_repository.get_user_teams(user_id).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_user_invites(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<TeamInviteDetails>, TeamError> {
        self.team_repository.get_user_team_invites(user_id).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_team_invites(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
    ) -> Result<Vec<TeamInviteDetails>, TeamError> {
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();
        self.team_repository.get_team_invites(&team_id).await
    }

    #[tracing::instrument(skip_all, fields(team_id = %entity_access_receipt.entity().entity_id), err)]
    async fn patch_team(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        req: &PatchTeamRequest,
    ) -> Result<(), TeamError> {
        let actor_user_id = entity_access_receipt
            .get_authenticated_user()
            .map_err(TeamError::AccessError)?
            .clone()
            .into_owned();
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();

        if let Some(change) = &req.member_crm_access {
            self.crm_access_rollout.require_enabled().await?;
            if req
                .user_role_updates
                .as_ref()
                .is_some_and(|updates| !updates.is_empty())
            {
                return Err(TeamError::BadRequest(
                    "change roles and CRM access in separate requests".into(),
                ));
            }
            self.team_repository
                .set_member_crm_access(team_id, &actor_user_id, &change.user_id, change.enabled)
                .await?;
        }

        if let Some(user_role_updates) = req.user_role_updates.as_ref() {
            if user_role_updates.iter().any(|u| u.role == TeamRole::Owner) {
                return Err(TeamError::BadRequest(
                    "cannot assign the Owner role".to_string(),
                ));
            }

            if !user_role_updates.is_empty() {
                let team = self.team_repository.get_team_by_id(&team_id).await?;

                if user_role_updates
                    .iter()
                    .any(|u| u.team_user_id.as_ref() == team.team.owner_id())
                {
                    return Err(TeamError::BadRequest(
                        "cannot downgrade the team owner's role".to_string(),
                    ));
                }

                for update in user_role_updates {
                    let previous_role = team
                        .members
                        .iter()
                        .find(|member| member.user_id == update.team_user_id)
                        .map(|member| member.role);
                    self.team_repository
                        .patch_team_user_role(&team_id, &update.team_user_id, update.role)
                        .await?;
                    self.publish_team_event(&TeamMacroEvent::member_role_changed(
                        TeamMemberRoleChangedMetadata {
                            team_id,
                            actor_user_id: actor_user_id.clone(),
                            member_id: update.team_user_id.clone(),
                            role: update.role,
                            previous_role,
                        },
                    ));
                }
            }
        }

        self.team_repository.patch_team(&team_id, req).await?;
        if req.name.is_some() || req.slug.is_some() {
            self.publish_team_event(&TeamMacroEvent::updated(TeamUpdatedMetadata {
                team_id,
                actor_user_id,
                name: req.name.clone(),
                slug: req.slug.clone(),
            }));
        }

        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_team_user_permissions(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<HashSet<roles_and_permissions::domain::model::PermissionId>, TeamError> {
        self.user_roles_and_permissions_service
            .get_user_permissions(user_id)
            .await
            .map_err(|e| TeamError::StorageLayerError(e.into()))
    }

    #[tracing::instrument(skip(self), err)]
    async fn set_team_crm_enabled(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        enabled: bool,
        backfill: bool,
    ) -> Result<PatchTeamCrmSettingsResponse, TeamError> {
        let _ = (entity_access_receipt, backfill);
        if !enabled {
            return Err(TeamError::BadRequest(
                "Manage member CRM access separately from mailbox contribution consent".into(),
            ));
        }
        Ok(PatchTeamCrmSettingsResponse {
            enabled: true,
            changed: false,
            backfill_enqueued: 0,
            backfill_failed: 0,
        })
    }

    #[tracing::instrument(skip(self), err)]
    async fn toggle_auto_join_domain(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
    ) -> Result<Option<String>, ToggleAutoJoinDomainError> {
        let actor_user_id = entity_access_receipt
            .get_authenticated_user()
            .map_err(TeamError::AccessError)?
            .clone()
            .into_owned();
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();

        let auto_join_domain = self
            .team_repository
            .toggle_auto_join_domain(&team_id)
            .await?;
        self.publish_team_event(&TeamMacroEvent::auto_join_domain_toggled(
            TeamAutoJoinDomainToggledMetadata {
                team_id,
                actor_user_id,
                auto_join_domain: auto_join_domain.clone(),
            },
        ));

        Ok(auto_join_domain)
    }

    #[tracing::instrument(skip(self), err)]
    async fn toggle_allow_non_admin_invites(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
    ) -> Result<bool, TeamError> {
        let team_id =
            macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id).unwrap();

        self.team_repository
            .toggle_allow_non_admin_invites(&team_id)
            .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn try_join_team_by_domain(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<TeamMember<'static>>, JoinTeamDirectlyError> {
        let Some(team_id) = self.team_repository.get_team_id_by_domain(user_id).await? else {
            return Ok(None);
        };

        self.join_team_directly(
            &team_id,
            user_id,
            TeamJoinMethod::DomainAutoJoin,
            SeatBilling::Billed,
        )
        .await
    }

    #[tracing::instrument(skip(self, entity_access_receipt, agent_user_id), fields(team_id = %entity_access_receipt.entity().entity_id), err)]
    async fn add_team_agent(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<TeamMember<'static>, JoinTeamDirectlyError> {
        let team_id = macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id)
            .map_err(|_| TeamError::TeamDoesNotExist)?;
        let added_by = entity_access_receipt
            .get_authenticated_user()
            .map_err(TeamError::AccessError)?
            .clone()
            .into_owned();

        self.join_team_directly(
            &team_id,
            agent_user_id,
            TeamJoinMethod::TeamAgent { added_by },
            SeatBilling::Included,
        )
        .await?
        .ok_or(JoinTeamDirectlyError::AlreadyMember)
    }

    #[tracing::instrument(skip(self, entity_access_receipt, agent_user_id), fields(team_id = %entity_access_receipt.entity().entity_id), err)]
    async fn undo_team_agent_join(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), RemoveUserFromTeamError> {
        let team_id = macro_uuid::string_to_uuid(&entity_access_receipt.entity().entity_id)
            .map_err(|_| RemoveUserFromTeamError::TeamDoesNotExist)?;

        // A billed seat leaves through `remove_user_from_team`, which takes it
        // off the subscription; removing it here would keep charging for it.
        if !self
            .team_repository
            .is_seat_included(&team_id, agent_user_id)
            .await?
        {
            let is_member = self
                .team_repository
                .get_all_team_members(&team_id)
                .await?
                .iter()
                .any(|member| member.user_id.as_ref() == agent_user_id.as_ref());

            return Err(if is_member {
                RemoveUserFromTeamError::SeatNotIncluded
            } else {
                RemoveUserFromTeamError::UserNotInTeam
            });
        }

        self.team_repository
            .remove_user_from_team(&team_id, agent_user_id)
            .await?;

        Ok(())
    }
}

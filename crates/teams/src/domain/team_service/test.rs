use std::str::FromStr;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    future::Future,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use channels::domain::{
    dm::{EnsureDms, EnsureDmsSummary},
    models::{
        AttachmentEntityReference, ChannelAttachmentType, ChannelParticipant, ChannelType,
        CreateChannelRequest, CreateChannelResponse, Sender,
    },
    ports::{ChannelAttachmentsPage, ChannelMessagesErr, ChannelMutationErr, ChannelService},
};
use entity_access::domain::models::{
    AdminTeamRole, EntityAccessReceipt, EntityType, MemberTeamRole, OwnerTeamRole,
    RequiredPermission,
};
use macro_event_broker::{EventBrokerError, MacroEvent, MacroEventBroker};
use macro_user_id::{email::Email, lowercased::Lowercase, user_id::MacroUserIdStr};
use models_pagination::{CreatedAt, Query};
use notification::domain::{
    models::{Notification, NotificationResult, request::SendNotificationRequest},
    service::{NotificationIngress, SendNotificationError},
};
use roles_and_permissions::domain::{
    model::{PermissionId, RoleId, UserRolesAndPermissionsError},
    port::UserRolesAndPermissionsService,
};

use super::invite_reminders::{InviteReminderReport, InviteReminderSender};
use crate::domain::{
    contacts_enqueuer::ContactsEnqueuer,
    crm_enqueuer::{CrmEnqueuer, NoOpCrmEnqueuer},
    events::TeamCreatedMetadata,
    open_seat_release::OpenSeatRelease,
    team_analytics::{TeamAnalytics, TeamAnalyticsEvent},
    team_crm_settings_repo::NoOpTeamCrmSettingsRepository,
};

fn test_team_receipt<T: RequiredPermission>(
    team_id: uuid::Uuid,
    user_id: &MacroUserIdStr<'_>,
) -> EntityAccessReceipt<T> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user_id.clone().into_owned(),
        &team_id.to_string(),
        EntityType::Team,
    )
}

use super::*;
use crate::domain::{
    customer_repo::CustomerRepository,
    model::{
        AcceptedTeamInvite, CustomerError, DueInviteReminder, ItemQuantityChange,
        JoinTeamDirectlyError, PatchTeamRequest, PatchTeamUserRole, RemoveTeamInviteError,
        RemoveUserFromAllTeamsError, RemoveUserFromTeamError, SeatDowngrade, SeatPlan,
        SetTeamMemberPlanError, Team, TeamError, TeamInvite, TeamInviteDetails, TeamInviteLinkTeam,
        TeamInviteLinkToken, TeamInviteSnapshot, TeamMember, TeamPlan, TeamRole, TeamWithMembers,
        ToggleAutoJoinDomainError,
    },
    owned_entity_cleanup::ClearedTeam,
    subscription_items::{TeamSubscriptionItems, TeamSubscriptionItemsError},
    team_repo::TeamRepository,
};

mod crm_member_access;
mod delete_team;
mod directory_changes;
mod invite_link;
mod personal_plans;
mod team_agent;

use delete_team::{Journal, RecordingOwnedEntityCleanup, Step};

// Historical thresholds are regression fixtures, not membership policy.
const FORMER_FREE_MEMBER_LIMIT: i32 = 5;
const FORMER_IDEA_MEMBER_LIMIT: i32 = 3;

// -- Mock TeamRepository --

#[derive(Clone)]
struct MockTeamRepository {
    invites_to_return: Vec<TeamInvite<'static>>,
    team_name: String,
    mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>>,
    team_for_get_by_id: Option<Team>,
    team_subscription_id: Option<stripe::SubscriptionId>,
    team_subscription_id_lookup_calls: Arc<Mutex<usize>>,
    fail_team_subscription_id_lookup: bool,
    backfilled_subscription_id: Arc<Mutex<Option<stripe::SubscriptionId>>>,
    stripe_customer_id: Option<stripe::CustomerId>,
    stripe_customer_id_lookup_calls: Arc<Mutex<usize>>,
    team_payment_status: bool,
    team_payment_status_lookup_calls: Arc<Mutex<usize>>,
    fail_team_payment_status_lookup: bool,
    enterprise: bool,
    enterprise_status_lookup_calls: Arc<Mutex<usize>>,
    fail_enterprise_status_lookup: bool,
    team_members: Vec<TeamMember<'static>>,
    /// Members whose seat is included (agent teammates), never billed.
    seat_included_members: Vec<String>,
    accepted_invite: Option<AcceptedTeamInvite<'static>>,
    removed_member: Option<TeamMember<'static>>,
    removed_member_crm_access: bool,
    crm_access_changes: Arc<Mutex<Vec<(uuid::Uuid, String, String, bool)>>>,
    rolled_back_crm_access: Arc<Mutex<Vec<bool>>>,
    rollback_accept_calls: Arc<Mutex<usize>>,
    rollback_remove_calls: Arc<Mutex<usize>>,
    fail_rollback_accept: bool,
    fail_rollback_remove: bool,
    patch_team_user_role_calls: Arc<Mutex<Vec<(uuid::Uuid, String, TeamRole)>>>,
    fail_patch_team_user_role_at: Option<usize>,
    patch_team_member_plan_calls: Arc<Mutex<Vec<(uuid::Uuid, String, SeatPlan)>>>,
    fail_patch_team_member_plan: bool,
    patch_team_name_calls: Arc<Mutex<Vec<(uuid::Uuid, Option<String>, Option<String>)>>>,
    fail_patch_team: bool,
    created_team: Team,
    create_team_calls: Arc<Mutex<Vec<(String, String)>>>,
    github_installation_move_calls: Arc<Mutex<Vec<(String, uuid::Uuid)>>>,
    subscription_update_calls: Arc<Mutex<Vec<(uuid::Uuid, String)>>>,
    payment_update_calls: Arc<Mutex<Vec<(uuid::Uuid, bool)>>>,
    fail_github_installation_move: bool,
    fail_invite_users_to_team: bool,
    invite_users_to_team_calls: Arc<Mutex<usize>>,
    new_invite_emails: Option<Vec<String>>,
    pending_team_invites: Vec<TeamInviteDetails>,
    invite_by_id: Option<TeamInvite<'static>>,
    delete_invite_calls: Arc<Mutex<Vec<(uuid::Uuid, uuid::Uuid)>>>,
    fail_delete_invite: bool,
    get_team_by_id_calls: Arc<Mutex<usize>>,
    team_id_for_domain: Option<uuid::Uuid>,
    team_plan: Option<TeamPlan>,
    seat_count: i32,
    add_user_to_team_result: Option<TeamMember<'static>>,
    add_user_to_team_calls: Arc<Mutex<usize>>,
    /// The `seat_included` flag of each `add_user_to_team` call.
    added_seat_included: Arc<Mutex<Vec<bool>>>,
    /// What `is_seat_included` answers for every member.
    seat_included: bool,
    /// The `seat_included` flag of each `rollback_remove_user_from_team` call.
    rolled_back_seat_included: Arc<Mutex<Vec<bool>>>,
    remove_user_calls: Arc<Mutex<usize>>,
    auto_join_toggle_calls: Arc<Mutex<Vec<uuid::Uuid>>>,
    created_auto_join_domains: Arc<Mutex<Vec<Option<String>>>>,
    auto_join_toggle_result: Option<String>,
    fail_auto_join_toggle: bool,
    allow_non_admin_invites: bool,
    caller_team_role: Option<TeamRole>,
    non_admin_invites_toggle_calls: Arc<Mutex<Vec<uuid::Uuid>>>,
    delete_team_calls: Arc<Mutex<Vec<uuid::Uuid>>>,
    fail_delete_team: bool,
    fail_get_all_team_members: bool,
    team_ids: Vec<uuid::Uuid>,
    reject_owner: bool,
    user_teams: Vec<Team>,
    /// What `get_user_teams` returns once `add_user_to_team` has run, to model
    /// a membership created concurrently.
    user_teams_after_add: Option<Vec<Team>>,
    journal: Journal,
    invite_link: Arc<Mutex<Option<TeamInviteLinkToken>>>,
    invite_link_creator: Arc<Mutex<Option<MacroUserIdStr<'static>>>>,
    invite_link_team: Option<TeamInviteLinkTeam>,
    /// What `claim_due_invite_reminders` hands out, once.
    due_invite_reminders: Arc<Mutex<Vec<DueInviteReminder>>>,
    /// What `get_user_display_name` returns for every user.
    user_display_name: Option<String>,
    fail_user_display_name: bool,
}

impl MockTeamRepository {
    fn new(
        invites: Vec<TeamInvite<'static>>,
        team_name: &str,
        mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>>,
    ) -> Self {
        Self {
            invites_to_return: invites,
            team_name: team_name.to_string(),
            mark_sent_calls,
            team_for_get_by_id: None,
            team_subscription_id: None,
            team_subscription_id_lookup_calls: Arc::new(Mutex::new(0)),
            fail_team_subscription_id_lookup: false,
            backfilled_subscription_id: Arc::new(Mutex::new(None)),
            stripe_customer_id: None,
            stripe_customer_id_lookup_calls: Arc::new(Mutex::new(0)),
            team_payment_status: true,
            team_payment_status_lookup_calls: Arc::new(Mutex::new(0)),
            fail_team_payment_status_lookup: false,
            enterprise: false,
            enterprise_status_lookup_calls: Arc::new(Mutex::new(0)),
            fail_enterprise_status_lookup: false,
            team_members: Vec::new(),
            seat_included_members: Vec::new(),
            accepted_invite: None,
            removed_member: None,
            removed_member_crm_access: true,
            crm_access_changes: Arc::new(Mutex::new(Vec::new())),
            rolled_back_crm_access: Arc::new(Mutex::new(Vec::new())),
            rollback_accept_calls: Arc::new(Mutex::new(0)),
            rollback_remove_calls: Arc::new(Mutex::new(0)),
            fail_rollback_accept: false,
            fail_rollback_remove: false,
            patch_team_user_role_calls: Arc::new(Mutex::new(Vec::new())),
            patch_team_member_plan_calls: Arc::new(Mutex::new(Vec::new())),
            fail_patch_team_member_plan: false,
            fail_patch_team_user_role_at: None,
            patch_team_name_calls: Arc::new(Mutex::new(Vec::new())),
            fail_patch_team: false,
            created_team: Team::new(
                uuid::Uuid::from_u128(1000),
                "Created Team".to_string(),
                "CREATED_TEAM".to_string(),
                MacroUserIdStr::parse_from_str("macro|owner@example.com")
                    .unwrap()
                    .into_owned(),
                false,
                false,
            ),
            create_team_calls: Arc::new(Mutex::new(Vec::new())),
            github_installation_move_calls: Arc::new(Mutex::new(Vec::new())),
            subscription_update_calls: Arc::new(Mutex::new(Vec::new())),
            payment_update_calls: Arc::new(Mutex::new(Vec::new())),
            fail_github_installation_move: false,
            fail_invite_users_to_team: false,
            invite_users_to_team_calls: Arc::new(Mutex::new(0)),
            new_invite_emails: None,
            pending_team_invites: Vec::new(),
            invite_by_id: None,
            delete_invite_calls: Arc::new(Mutex::new(Vec::new())),
            fail_delete_invite: false,
            get_team_by_id_calls: Arc::new(Mutex::new(0)),
            team_id_for_domain: None,
            team_plan: None,
            seat_count: 0,
            add_user_to_team_result: None,
            add_user_to_team_calls: Arc::new(Mutex::new(0)),
            added_seat_included: Arc::new(Mutex::new(Vec::new())),
            seat_included: false,
            rolled_back_seat_included: Arc::new(Mutex::new(Vec::new())),
            remove_user_calls: Arc::new(Mutex::new(0)),
            auto_join_toggle_calls: Arc::new(Mutex::new(Vec::new())),
            created_auto_join_domains: Arc::new(Mutex::new(Vec::new())),
            auto_join_toggle_result: Some("example.com".to_string()),
            fail_auto_join_toggle: false,
            allow_non_admin_invites: true,
            caller_team_role: Some(TeamRole::Member),
            non_admin_invites_toggle_calls: Arc::new(Mutex::new(Vec::new())),
            delete_team_calls: Arc::new(Mutex::new(Vec::new())),
            fail_delete_team: false,
            fail_get_all_team_members: false,
            team_ids: Vec::new(),
            reject_owner: false,
            user_teams: Vec::new(),
            user_teams_after_add: None,
            journal: Journal::default(),
            invite_link: Arc::new(Mutex::new(None)),
            invite_link_creator: Arc::new(Mutex::new(None)),
            invite_link_team: None,
            due_invite_reminders: Arc::new(Mutex::new(Vec::new())),
            user_display_name: Some("Olivia Owner".to_string()),
            fail_user_display_name: false,
        }
    }

    fn with_team(mut self, team: Team) -> Self {
        self.team_for_get_by_id = Some(team);
        self
    }

    fn with_enterprise(mut self, enterprise: bool) -> Self {
        self.enterprise = enterprise;
        self
    }

    fn with_team_members(mut self, members: Vec<TeamMember<'static>>) -> Self {
        self.team_members = members;
        self
    }

    fn with_allow_non_admin_invites(mut self, allow: bool) -> Self {
        self.allow_non_admin_invites = allow;
        self
    }

    fn with_caller_team_role(mut self, role: Option<TeamRole>) -> Self {
        self.caller_team_role = role;
        self
    }
}

impl TeamRepository for MockTeamRepository {
    async fn set_member_crm_access(
        &self,
        team_id: uuid::Uuid,
        actor: &MacroUserIdStr<'_>,
        target: &MacroUserIdStr<'_>,
        enabled: bool,
    ) -> Result<(), TeamError> {
        self.crm_access_changes.lock().unwrap().push((
            team_id,
            actor.to_string(),
            target.to_string(),
            enabled,
        ));
        Ok(())
    }

    fn is_seat_included(
        &self,
        _: &uuid::Uuid,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send {
        let seat_included = self.seat_included;
        async move { Ok(seat_included) }
    }

    fn get_user_billed_seat(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<crate::domain::model::UserTeamSeat>, TeamError>> + Send
    {
        async move { Ok(None) }
    }

    fn get_stripe_customer_id(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<stripe::CustomerId>, TeamError>> + Send {
        *self.stripe_customer_id_lookup_calls.lock().unwrap() += 1;
        let customer_id = self.stripe_customer_id.clone();
        async move { Ok(customer_id) }
    }

    fn get_team_subscription_id(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<Option<stripe::SubscriptionId>, TeamError>> + Send {
        *self.team_subscription_id_lookup_calls.lock().unwrap() += 1;
        let subscription_id = self
            .backfilled_subscription_id
            .lock()
            .unwrap()
            .clone()
            .or_else(|| self.team_subscription_id.clone());
        let fail = self.fail_team_subscription_id_lookup;
        async move {
            if fail {
                Err(TeamError::StorageLayerError(anyhow::anyhow!(
                    "team subscription id lookup failed"
                )))
            } else {
                Ok(subscription_id)
            }
        }
    }

    fn get_team_payment_status(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send {
        *self.team_payment_status_lookup_calls.lock().unwrap() += 1;
        let team_payment_status = self
            .payment_update_calls
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|(id, _)| id == team_id)
            .map(|(_, paying)| *paying)
            .unwrap_or(self.team_payment_status);
        let fail = self.fail_team_payment_status_lookup;
        async move {
            if fail {
                Err(TeamError::StorageLayerError(anyhow::anyhow!(
                    "team payment status lookup failed"
                )))
            } else {
                Ok(team_payment_status)
            }
        }
    }

    fn get_team_enterprise_status(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send {
        *self.enterprise_status_lookup_calls.lock().unwrap() += 1;
        let enterprise = self.enterprise;
        let fail = self.fail_enterprise_status_lookup;
        async move {
            if fail {
                Err(TeamError::StorageLayerError(anyhow::anyhow!(
                    "enterprise status lookup failed"
                )))
            } else {
                Ok(enterprise)
            }
        }
    }

    fn get_team_owner(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<MacroUserIdStr<'static>, TeamError>> + Send {
        let owner_id = self
            .team_for_get_by_id
            .as_ref()
            .unwrap_or(&self.created_team)
            .owner_id()
            .to_string();
        async move {
            MacroUserIdStr::parse_from_str(&owner_id)
                .map(|owner| owner.into_owned())
                .map_err(|error| TeamError::StorageLayerError(error.into()))
        }
    }

    fn has_user_trialed(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send {
        async { Ok(false) }
    }

    fn create_team(
        &self,
        _: &MacroUserIdStr<'_>,
        team_name: &str,
        team_slug: &str,
        _: Option<&stripe::SubscriptionId>,
        _: SeatPlan,
        auto_join_domain: Option<&str>,
    ) -> impl Future<Output = Result<Team, CreateTeamError>> + Send {
        self.create_team_calls
            .lock()
            .unwrap()
            .push((team_name.to_string(), team_slug.to_string()));
        self.created_auto_join_domains
            .lock()
            .unwrap()
            .push(auto_join_domain.map(str::to_owned));
        let team = self.created_team.clone();
        async move { Ok(team) }
    }

    fn move_github_app_installation_to_team_if_exists(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), CreateTeamError>> + Send {
        self.github_installation_move_calls
            .lock()
            .unwrap()
            .push((user_id.as_ref().to_string(), *team_id));
        let fail = self.fail_github_installation_move;
        async move {
            if fail {
                Err(CreateTeamError::StorageLayerError(anyhow::anyhow!(
                    "github installation move failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn invite_users_to_team(
        &self,
        _: &uuid::Uuid,
        _: &MacroUserIdStr<'_>,
        _: non_empty::NonEmpty<&[Email<Lowercase<'_>>]>,
        _: bool,
    ) -> impl Future<Output = Result<Vec<TeamInvite<'_>>, InviteUsersToTeamError>> + Send {
        *self.invite_users_to_team_calls.lock().unwrap() += 1;
        let invites = self.invites_to_return.clone();
        let fail = self.fail_invite_users_to_team;
        async move {
            if fail {
                Err(InviteUsersToTeamError::StorageLayerError(anyhow::anyhow!(
                    "invite failed"
                )))
            } else {
                Ok(invites)
            }
        }
    }

    fn get_new_invites(
        &self,
        _: &uuid::Uuid,
        invites: non_empty::NonEmpty<&[Email<Lowercase<'_>>]>,
    ) -> impl Future<Output = Result<Vec<Email<Lowercase<'static>>>, InviteUsersToTeamError>> + Send
    {
        let invites = self.new_invite_emails.clone().unwrap_or_else(|| {
            invites
                .iter()
                .map(|email| email.as_ref().to_owned())
                .collect()
        });
        async move {
            Ok(invites
                .iter()
                .map(|email| {
                    Email::parse_from_str(email)
                        .expect("test emails should be valid")
                        .into_owned()
                        .lowercase()
                })
                .collect())
        }
    }

    fn mark_invites_sent(
        &self,
        invite_ids: &[uuid::Uuid],
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        self.mark_sent_calls
            .lock()
            .unwrap()
            .push(invite_ids.to_vec());
        async { Ok(()) }
    }

    fn claim_due_invite_reminders(
        &self,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<DueInviteReminder>, TeamError>> + Send {
        let mut due = self.due_invite_reminders.lock().unwrap();
        let take = due.len().min(usize::try_from(limit).unwrap_or(0));
        let claimed: Vec<_> = due.drain(..take).collect();
        async move { Ok(claimed) }
    }

    fn remove_user_from_team(
        &self,
        _: &uuid::Uuid,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<RemovedTeamMember<'static>, RemoveUserFromTeamError>> + Send
    {
        *self.remove_user_calls.lock().unwrap() += 1;
        let reject_owner = self.reject_owner;
        let mut removed_member = self.removed_member.clone();
        let crm_access = self.removed_member_crm_access;
        if let Some(member) = removed_member.as_mut()
            && let Some((_, _, plan)) = self
                .patch_team_member_plan_calls
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find(|(_, user, _)| user == member.user_id.as_ref())
        {
            member.plan = *plan;
        }
        async move {
            if reject_owner {
                Err(RemoveUserFromTeamError::CannotRemoveOwner)
            } else {
                removed_member
                    .map(|member| RemovedTeamMember { member, crm_access })
                    .ok_or(RemoveUserFromTeamError::UserNotInTeam)
            }
        }
    }

    fn get_team_invite_by_id(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<TeamInvite<'_>, TeamError>> + Send {
        // Accepting an invite reads it first; the invite being accepted
        // stands in when a test sets no other.
        let invite = self.invite_by_id.clone().or_else(|| {
            self.accepted_invite.as_ref().map(|accepted| TeamInvite {
                team_id: accepted.invite.team_id,
                team_invite_id: accepted.invite.id,
                email: accepted.invite.email.clone(),
                is_agent: accepted.invite.is_agent,
            })
        });
        async move { invite.ok_or(TeamError::TeamInviteDoesNotExist) }
    }

    fn delete_team_invite(
        &self,
        team_id: &uuid::Uuid,
        invite_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), RemoveTeamInviteError>> + Send {
        self.delete_invite_calls
            .lock()
            .unwrap()
            .push((*team_id, *invite_id));
        let fail = self.fail_delete_invite;
        async move {
            if fail {
                Err(RemoveTeamInviteError::StorageLayerError(anyhow::anyhow!(
                    "invite deletion failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn update_team_subscription(
        &self,
        team_id: &uuid::Uuid,
        subscription_id: &stripe::SubscriptionId,
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        self.subscription_update_calls
            .lock()
            .unwrap()
            .push((*team_id, subscription_id.to_string()));
        *self.backfilled_subscription_id.lock().unwrap() = Some(subscription_id.clone());
        async { Ok(()) }
    }

    fn update_team_payment_status(
        &self,
        team_id: &uuid::Uuid,
        paying: bool,
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        self.payment_update_calls
            .lock()
            .unwrap()
            .push((*team_id, paying));
        async { Ok(()) }
    }

    fn delete_team(
        &self,
        cleared: &ClearedTeam,
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        self.delete_team_calls
            .lock()
            .unwrap()
            .push(cleared.team_id());
        self.journal.record(Step::DeleteTeam {
            team_id: cleared.team_id(),
            bot_ids: cleared.bot_ids().to_vec(),
        });
        let fail = self.fail_delete_team;
        async move {
            if fail {
                Err(TeamError::StorageLayerError(anyhow::anyhow!(
                    "team deletion failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn get_all_team_members(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<TeamMember<'_>>, TeamError>> + Send {
        let members = self.team_members.clone();
        let fail = self.fail_get_all_team_members;
        async move {
            if fail {
                Err(TeamError::StorageLayerError(anyhow::anyhow!(
                    "member lookup failed"
                )))
            } else {
                Ok(members)
            }
        }
    }

    fn accept_team_invite(
        &self,
        _: &uuid::Uuid,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<AcceptedTeamInvite<'static>, TeamError>> + Send {
        let accepted_invite = self.accepted_invite.clone();
        async move { accepted_invite.ok_or(TeamError::TeamInviteDoesNotExist) }
    }

    fn rollback_accept_team_invite(
        &self,
        _: &AcceptedTeamInvite<'_>,
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        *self.rollback_accept_calls.lock().unwrap() += 1;
        let fail = self.fail_rollback_accept;
        async move {
            if fail {
                Err(TeamError::StorageLayerError(anyhow::anyhow!(
                    "rollback failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn rollback_remove_user_from_team(
        &self,
        removed_member: &RemovedTeamMember<'_>,
        seat_included: bool,
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        *self.rollback_remove_calls.lock().unwrap() += 1;
        self.rolled_back_crm_access
            .lock()
            .unwrap()
            .push(removed_member.crm_access);
        self.rolled_back_seat_included
            .lock()
            .unwrap()
            .push(seat_included);
        let fail = self.fail_rollback_remove;
        async move {
            if fail {
                Err(TeamError::StorageLayerError(anyhow::anyhow!(
                    "rollback failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn is_user_member_of_team(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send {
        async { Ok(true) }
    }

    fn get_team_members(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<TeamMember<'_>>, TeamError>> + Send {
        let mut members = self.team_members.clone();
        for member in &mut members {
            if let Some((_, _, plan)) = self
                .patch_team_member_plan_calls
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find(|(_, user, _)| user == member.user_id.as_ref())
            {
                member.plan = *plan;
            }
        }
        async move { Ok(members) }
    }

    fn get_billable_team_members(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<TeamMember<'static>>, TeamError>> + Send {
        let members = self.get_team_members(team_id);
        let included = self.seat_included_members.clone();
        async move {
            Ok(members
                .await?
                .into_iter()
                .filter(|member| !included.contains(&member.user_id.as_ref().to_string()))
                .map(TeamMember::into_owned)
                .collect())
        }
    }

    fn bulk_is_member_of_other_team(
        &self,
        _: non_empty::NonEmpty<&[uuid::Uuid]>,
        _: non_empty::NonEmpty<&[MacroUserIdStr<'_>]>,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'_>>, TeamError>> + Send {
        async { unimplemented!() }
    }

    fn get_team_by_id(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<TeamWithMembers, TeamError>> + Send {
        *self.get_team_by_id_calls.lock().unwrap() += 1;
        let team = self.team_for_get_by_id.clone();
        let members = self.team_members.clone();
        async move {
            let team = team.ok_or(TeamError::TeamDoesNotExist)?;
            Ok(TeamWithMembers {
                crm_member_access: HashMap::new(),
                team,
                members,
                scheduled_seat_plans: None,
            })
        }
    }

    fn get_user_teams(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<Team>, TeamError>> + Send {
        let teams = match &self.user_teams_after_add {
            Some(teams) if *self.add_user_to_team_calls.lock().unwrap() > 0 => teams.clone(),
            _ => self.user_teams.clone(),
        };
        async move { Ok(teams) }
    }

    fn get_user_team_invites(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<TeamInviteDetails>, TeamError>> + Send {
        async { unimplemented!() }
    }

    fn get_team_invites(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<TeamInviteDetails>, TeamError>> + Send {
        let invites = self.pending_team_invites.clone();
        async move { Ok(invites) }
    }

    fn get_team_name(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<String, TeamError>> + Send {
        let name = self.team_name.clone();
        async move { Ok(name) }
    }

    fn get_user_display_name(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<String>, TeamError>> + Send {
        let result = if self.fail_user_display_name {
            Err(TeamError::StorageLayerError(anyhow::anyhow!(
                "name lookup failed"
            )))
        } else {
            Ok(self.user_display_name.clone())
        };
        async move { result }
    }

    fn patch_team(
        &self,
        team_id: &uuid::Uuid,
        req: &PatchTeamRequest,
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        self.patch_team_name_calls.lock().unwrap().push((
            *team_id,
            req.name.clone(),
            req.slug.clone(),
        ));
        let fail = self.fail_patch_team;
        async move {
            if fail {
                Err(TeamError::StorageLayerError(anyhow::anyhow!(
                    "team patch failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn get_team_role(
        &self,
        _: &uuid::Uuid,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<TeamRole>, TeamError>> + Send {
        let role = self.caller_team_role;
        async move { Ok(role) }
    }

    fn get_team_member(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<TeamMember<'_>, TeamError>> + Send {
        let mut member = self
            .team_members
            .iter()
            .find(|member| member.user_id.as_ref() == user_id.as_ref())
            .cloned();
        if let Some(member) = member.as_mut()
            && let Some((_, _, plan)) = self
                .patch_team_member_plan_calls
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find(|(_, user, _)| user == member.user_id.as_ref())
        {
            member.plan = *plan;
        }
        let team_id = *team_id;
        async move { member.ok_or(TeamError::TeamMemberNotFound(team_id)) }
    }

    fn patch_team_member_plan(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
        plan: SeatPlan,
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        self.patch_team_member_plan_calls.lock().unwrap().push((
            *team_id,
            user_id.as_ref().to_string(),
            plan,
        ));
        let fail = self.fail_patch_team_member_plan;
        async move {
            if fail {
                Err(TeamError::StorageLayerError(anyhow::anyhow!(
                    "plan patch failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn patch_team_user_role(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
        role: TeamRole,
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        let mut calls = self.patch_team_user_role_calls.lock().unwrap();
        calls.push((*team_id, user_id.as_ref().to_string(), role));
        let call_number = calls.len();
        let fail = self.fail_patch_team_user_role_at == Some(call_number);
        drop(calls);
        async move {
            if fail {
                Err(TeamError::StorageLayerError(anyhow::anyhow!(
                    "role patch failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn get_team_seat_count(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<i32, TeamError>> + Send {
        let seat_count = self.seat_count;
        async move { Ok(seat_count) }
    }

    fn get_team_plan(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<Option<TeamPlan>, TeamError>> + Send {
        let team_plan = self.team_plan;
        async move { Ok(team_plan) }
    }

    fn patch_team_plan(
        &self,
        _: &uuid::Uuid,
        _: TeamPlan,
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        async { unimplemented!() }
    }

    fn toggle_auto_join_domain(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Option<String>, ToggleAutoJoinDomainError>> + Send {
        self.auto_join_toggle_calls.lock().unwrap().push(*team_id);
        let result = self.auto_join_toggle_result.clone();
        let fail = self.fail_auto_join_toggle;
        async move {
            if fail {
                Err(ToggleAutoJoinDomainError::TeamError(
                    TeamError::StorageLayerError(anyhow::anyhow!("toggle failed")),
                ))
            } else {
                Ok(result)
            }
        }
    }

    fn get_team_allow_non_admin_invites(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send {
        let allow = self.allow_non_admin_invites;
        async move { Ok(allow) }
    }

    fn toggle_allow_non_admin_invites(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send {
        self.non_admin_invites_toggle_calls
            .lock()
            .unwrap()
            .push(*team_id);
        let toggled = !self.allow_non_admin_invites;
        async move { Ok(toggled) }
    }

    fn get_team_id_by_domain(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, TeamError>> + Send {
        let team_id = self.team_id_for_domain;
        async move { Ok(team_id) }
    }

    fn add_user_to_team(
        &self,
        _: &uuid::Uuid,
        _: &MacroUserIdStr<'_>,
        seat_included: bool,
    ) -> impl Future<Output = Result<Option<TeamMember<'static>>, TeamError>> + Send {
        *self.add_user_to_team_calls.lock().unwrap() += 1;
        self.added_seat_included.lock().unwrap().push(seat_included);
        let member = self.add_user_to_team_result.clone();
        async move { Ok(member) }
    }

    fn list_team_ids_after(
        &self,
        after_team_id: Option<uuid::Uuid>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<uuid::Uuid>, TeamError>> + Send {
        let mut team_ids = self
            .team_ids
            .iter()
            .copied()
            .filter(|team_id| after_team_id.is_none_or(|after| *team_id > after))
            .collect::<Vec<_>>();
        team_ids.sort();
        team_ids.truncate(limit as usize);
        async move { Ok(team_ids) }
    }

    fn get_team_invite_link(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<Option<TeamInviteLinkToken>, TeamError>> + Send {
        let token = *self.invite_link.lock().unwrap();
        async move { Ok(token) }
    }

    fn set_team_invite_link(
        &self,
        _: &uuid::Uuid,
        token: &TeamInviteLinkToken,
        created_by: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        *self.invite_link.lock().unwrap() = Some(*token);
        *self.invite_link_creator.lock().unwrap() = Some(created_by.clone().into_owned());
        async { Ok(()) }
    }

    fn get_team_invite_link_creator(
        &self,
        token: &TeamInviteLinkToken,
    ) -> impl Future<Output = Result<Option<MacroUserIdStr<'static>>, TeamError>> + Send {
        let creator = (*self.invite_link.lock().unwrap() == Some(*token))
            .then(|| self.invite_link_creator.lock().unwrap().clone())
            .flatten();
        async move { Ok(creator) }
    }

    fn delete_team_invite_link(
        &self,
        _: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), TeamError>> + Send {
        *self.invite_link.lock().unwrap() = None;
        async { Ok(()) }
    }

    fn get_team_by_invite_link(
        &self,
        token: &TeamInviteLinkToken,
    ) -> impl Future<Output = Result<Option<TeamInviteLinkTeam>, TeamError>> + Send {
        let team = (*self.invite_link.lock().unwrap() == Some(*token))
            .then(|| self.invite_link_team.clone())
            .flatten();
        async move { Ok(team) }
    }
}

// -- Recording InviteRewarder --

#[derive(Debug, Default)]
pub(super) struct RecordingInviteRewarder {
    pub(super) events: Mutex<Vec<crate::domain::invite_rewards::InviteRewardEvent>>,
}

impl crate::domain::invite_rewards::InviteRewarder for RecordingInviteRewarder {
    fn reward_inviter(
        &self,
        event: crate::domain::invite_rewards::InviteRewardEvent,
    ) -> crate::domain::invite_rewards::InviteRewardFuture<'_> {
        self.events.lock().unwrap().push(event);
        Box::pin(async { Ok(()) })
    }
}

// -- Mock CustomerRepository --

#[derive(Clone)]
struct MockCustomerRepository {
    billing_lock: Arc<tokio::sync::Mutex<()>>,
    renewal_read_pause: Option<(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>)>,
    renewal_reads: Arc<AtomicUsize>,
    subscription_id: stripe::SubscriptionId,
    increment_calls: Arc<Mutex<Vec<(String, u64)>>>,
    decrement_calls: Arc<Mutex<Vec<(String, u64)>>>,
    seat_plan_calls: Arc<Mutex<Vec<(String, SeatPlan, u64)>>>,
    move_seat_calls: Arc<Mutex<Vec<(String, SeatPlan, SeatPlan)>>>,
    schedule_calls: Arc<Mutex<Vec<(String, String, Option<SeatDowngrade>)>>>,
    /// How often the mocked subscription bills.
    interval: crate::domain::model::BillingCadence,
    pending_plan: Option<SeatPlan>,
    pending_plans: HashMap<String, crate::domain::model::ScheduledSeatPlan>,
    pending_plans_calls: Arc<Mutex<Vec<String>>>,
    fail_pending_plans: bool,
    renewed_plans: Vec<(String, SeatPlan)>,
    acknowledged: Arc<Mutex<usize>>,
    fail_move_seat: bool,
    convert_calls: Arc<Mutex<Vec<(String, uuid::Uuid, String)>>>,
    subscription_lookup_calls: Arc<Mutex<usize>>,
    fail_increment: bool,
    fail_decrement: bool,
    no_active_subscription: bool,
    fail_subscription_lookup: bool,
    item_change_calls: Arc<Mutex<Vec<(String, Vec<ItemQuantityChange>, String)>>>,
    /// Seats the subscription bills per plan; `set_seat_count` updates it.
    seat_counts: Arc<Mutex<BTreeMap<SeatPlan, u64>>>,
    set_seat_count_calls: Arc<Mutex<Vec<(String, SeatPlan, u64)>>>,
    /// Personal subscriptions the customer pays for; ending them empties it.
    personal_subscriptions: Arc<Mutex<Vec<stripe::SubscriptionId>>>,
    /// Customers whose personal plans were ended, in order.
    ended_personal_calls: Arc<Mutex<Vec<String>>>,
    fail_end_personal: bool,
    journal: Journal,
}

impl Default for MockCustomerRepository {
    fn default() -> Self {
        Self {
            billing_lock: Arc::new(tokio::sync::Mutex::new(())),
            renewal_read_pause: None,
            renewal_reads: Arc::new(AtomicUsize::new(0)),
            subscription_id: "sub_test".parse().unwrap(),
            increment_calls: Arc::new(Mutex::new(Vec::new())),
            decrement_calls: Arc::new(Mutex::new(Vec::new())),
            seat_plan_calls: Arc::new(Mutex::new(Vec::new())),
            move_seat_calls: Arc::new(Mutex::new(Vec::new())),
            schedule_calls: Arc::new(Mutex::new(Vec::new())),
            interval: crate::domain::model::BillingCadence::Month,
            pending_plan: None,
            pending_plans: HashMap::new(),
            pending_plans_calls: Arc::new(Mutex::new(Vec::new())),
            fail_pending_plans: false,
            renewed_plans: Vec::new(),
            acknowledged: Arc::new(Mutex::new(0)),
            fail_move_seat: false,
            convert_calls: Arc::new(Mutex::new(Vec::new())),
            subscription_lookup_calls: Arc::new(Mutex::new(0)),
            fail_increment: false,
            fail_decrement: false,
            no_active_subscription: false,
            fail_subscription_lookup: false,
            item_change_calls: Arc::new(Mutex::new(Vec::new())),
            seat_counts: Arc::new(Mutex::new(BTreeMap::from([(SeatPlan::Premium, 1)]))),
            set_seat_count_calls: Arc::new(Mutex::new(Vec::new())),
            personal_subscriptions: Arc::new(Mutex::new(Vec::new())),
            ended_personal_calls: Arc::new(Mutex::new(Vec::new())),
            fail_end_personal: false,
            journal: Journal::default(),
        }
    }
}

impl MockCustomerRepository {
    /// A subscription billing `seats` on each plan.
    fn billing(seats: impl IntoIterator<Item = (SeatPlan, u64)>) -> Self {
        Self {
            seat_counts: Arc::new(Mutex::new(seats.into_iter().collect())),
            ..Default::default()
        }
    }
}

impl CustomerRepository for MockCustomerRepository {
    type TeamBillingGuard = tokio::sync::OwnedMutexGuard<()>;

    async fn lock_team_billing(
        &self,
        _: &uuid::Uuid,
    ) -> Result<Self::TeamBillingGuard, CustomerError> {
        Ok(self.billing_lock.clone().lock_owned().await)
    }

    async fn scheduled_seat_plan(
        &self,
        _: &stripe::SubscriptionId,
        _: &stripe::SubscriptionScheduleId,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<crate::domain::model::ScheduledSeatPlan>, CustomerError> {
        Ok(None)
    }

    async fn pending_seat_plan(
        &self,
        _: &stripe::SubscriptionId,
        user: &MacroUserIdStr<'_>,
    ) -> Result<Option<crate::domain::model::ScheduledSeatPlan>, CustomerError> {
        let pending = self
            .schedule_calls
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|(_, member, _)| member == user.as_ref())
            .map(|(_, _, downgrade)| downgrade.map(|downgrade| downgrade.to))
            .unwrap_or(self.pending_plan);
        Ok(pending.map(|plan| crate::domain::model::ScheduledSeatPlan {
            plan,
            effective_at: chrono::Utc::now() + chrono::Duration::days(10),
        }))
    }

    async fn pending_seat_plans(
        &self,
        subscription: &stripe::SubscriptionId,
    ) -> Result<HashMap<String, crate::domain::model::ScheduledSeatPlan>, CustomerError> {
        self.pending_plans_calls
            .lock()
            .unwrap()
            .push(subscription.to_string());
        if self.fail_pending_plans {
            return Err(CustomerError::StorageLayerError(anyhow::anyhow!(
                "pending seat plans failed"
            )));
        }
        Ok(self.pending_plans.clone())
    }

    async fn schedule_seat_plan(
        &self,
        sub: &stripe::SubscriptionId,
        user: &MacroUserIdStr<'_>,
        downgrade: Option<SeatDowngrade>,
    ) -> Result<(), CustomerError> {
        self.schedule_calls
            .lock()
            .unwrap()
            .push((sub.to_string(), user.to_string(), downgrade));
        Ok(())
    }
    async fn upgrade_personal_plan(
        &self,
        _: &stripe::SubscriptionId,
        _: SeatPlan,
        _: bool,
    ) -> Result<(), CustomerError> {
        Ok(())
    }
    async fn renewed_seat_plans(
        &self,
        _: &stripe::SubscriptionId,
    ) -> Result<Vec<(String, SeatPlan)>, CustomerError> {
        let plans = if *self.acknowledged.lock().unwrap() == 0 {
            self.renewed_plans.clone()
        } else {
            Vec::new()
        };
        if self.renewal_reads.fetch_add(1, Ordering::SeqCst) == 0
            && let Some((read, resume)) = &self.renewal_read_pause
        {
            read.notify_one();
            resume.notified().await;
        }
        Ok(plans)
    }
    async fn acknowledge_renewed_seat_plans(
        &self,
        _: &stripe::SubscriptionId,
    ) -> Result<(), CustomerError> {
        *self.acknowledged.lock().unwrap() += 1;
        Ok(())
    }

    fn convert_subscription_to_team(
        &self,
        subscription_id: &stripe::SubscriptionId,
        team_id: &uuid::Uuid,
        team_owner_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send {
        self.convert_calls.lock().unwrap().push((
            subscription_id.to_string(),
            *team_id,
            team_owner_id.as_ref().to_string(),
        ));
        async { Ok(()) }
    }

    fn get_subscription_id_for_customer(
        &self,
        _: &stripe::CustomerId,
    ) -> impl Future<Output = Result<Option<stripe::SubscriptionId>, CustomerError>> + Send {
        *self.subscription_lookup_calls.lock().unwrap() += 1;
        let no_active_subscription = self.no_active_subscription;
        let fail_subscription_lookup = self.fail_subscription_lookup;
        let subscription_id = self.subscription_id.clone();
        async move {
            if fail_subscription_lookup {
                return Err(CustomerError::StorageLayerError(anyhow::anyhow!(
                    "stripe subscription lookup failed"
                )));
            }
            Ok((!no_active_subscription).then_some(subscription_id))
        }
    }

    fn seat_counts(
        &self,
        _: &stripe::SubscriptionId,
    ) -> impl Future<Output = Result<BTreeMap<SeatPlan, u64>, CustomerError>> + Send {
        let seats = self.seat_counts.lock().unwrap().clone();
        async move { Ok(seats) }
    }

    fn set_seat_count(
        &self,
        subscription_id: &stripe::SubscriptionId,
        plan: SeatPlan,
        quantity: u64,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send {
        self.set_seat_count_calls.lock().unwrap().push((
            subscription_id.to_string(),
            plan,
            quantity,
        ));
        self.seat_counts.lock().unwrap().insert(plan, quantity);
        async move { Ok(()) }
    }

    fn increment_seat_count(
        &self,
        subscription_id: &stripe::SubscriptionId,
        plan: SeatPlan,
        amount: u64,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send {
        self.increment_calls
            .lock()
            .unwrap()
            .push((subscription_id.to_string(), amount));
        self.seat_plan_calls
            .lock()
            .unwrap()
            .push((subscription_id.to_string(), plan, amount));
        let fail = self.fail_increment;
        async move {
            if fail {
                Err(CustomerError::StorageLayerError(anyhow::anyhow!(
                    "increment failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn decrement_seat_count(
        &self,
        subscription_id: &stripe::SubscriptionId,
        plan: SeatPlan,
        amount: u64,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send {
        self.decrement_calls
            .lock()
            .unwrap()
            .push((subscription_id.to_string(), amount));
        self.seat_plan_calls
            .lock()
            .unwrap()
            .push((subscription_id.to_string(), plan, amount));
        let fail = self.fail_decrement;
        async move {
            if fail {
                Err(CustomerError::StorageLayerError(anyhow::anyhow!(
                    "decrement failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn move_seat(
        &self,
        subscription_id: &stripe::SubscriptionId,
        from: SeatPlan,
        to: SeatPlan,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send {
        self.move_seat_calls
            .lock()
            .unwrap()
            .push((subscription_id.to_string(), from, to));
        let fail = self.fail_move_seat;
        async move {
            if fail {
                Err(CustomerError::StorageLayerError(anyhow::anyhow!(
                    "move seat failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    async fn replay_item_change(&self, _idempotency_key: &str) -> Result<bool, CustomerError> {
        Ok(false)
    }

    async fn change_item_quantities(
        &self,
        subscription_id: &stripe::SubscriptionId,
        changes: Vec<ItemQuantityChange>,
        _proration: crate::domain::model::ItemProration,
        idempotency_key: &str,
    ) -> Result<(), CustomerError> {
        self.item_change_calls.lock().unwrap().push((
            subscription_id.to_string(),
            changes,
            idempotency_key.to_string(),
        ));
        Ok(())
    }

    async fn create_computer_price(
        &self,
        _: &stripe::PriceId,
        _: &str,
        _: &str,
    ) -> Result<stripe::PriceId, CustomerError> {
        unimplemented!("not exercised by team service tests")
    }

    async fn add_computer_item(
        &self,
        _: &stripe::SubscriptionId,
        _: &stripe::PriceId,
        _: &str,
        _: Vec<ItemQuantityChange>,
        _: crate::domain::model::ItemProration,
        _: &str,
    ) -> Result<(), CustomerError> {
        unimplemented!("not exercised by team service tests")
    }

    async fn remove_subscription_item(
        &self,
        _: &stripe::SubscriptionId,
        _: &stripe::SubscriptionItemId,
        _: &str,
    ) -> Result<crate::domain::model::ItemRemoval, CustomerError> {
        unimplemented!("not exercised by team service tests")
    }

    async fn refund_computer_purchase(
        &self,
        _: &stripe::SubscriptionId,
        _: computer_id::ComputerId,
        _: &str,
    ) -> Result<Option<crate::domain::model::ComputerPurchaseCredit>, CustomerError> {
        unimplemented!("not exercised by team service tests")
    }

    async fn subscription_items(
        &self,
        _: &stripe::SubscriptionId,
    ) -> Result<Vec<crate::domain::model::SubscriptionItemView>, CustomerError> {
        unimplemented!("not exercised by team service tests")
    }

    async fn settle_item_change(
        &self,
        _: &str,
        _: Option<&stripe::SubscriptionId>,
    ) -> Result<crate::domain::model::ItemChangeSettlement, CustomerError> {
        unimplemented!("not exercised by team service tests")
    }

    async fn item_change_status(
        &self,
        _: &str,
    ) -> Result<Option<crate::domain::model::ItemChangeStatus>, CustomerError> {
        unimplemented!("not exercised by team service tests")
    }

    async fn subscription_terms(
        &self,
        _: &stripe::SubscriptionId,
    ) -> Result<crate::domain::model::SubscriptionTerms, CustomerError> {
        Ok(crate::domain::model::SubscriptionTerms {
            current_period_end: chrono::Utc::now() + chrono::Duration::days(10),
            interval: self.interval,
            currency: "usd".to_string(),
            trialing: false,
        })
    }

    async fn payment_terms(
        &self,
        _: &stripe::SubscriptionId,
    ) -> Result<crate::domain::model::PaymentTerms, CustomerError> {
        unimplemented!("not exercised by team service tests")
    }

    async fn preview_prorations(
        &self,
        _: &stripe::SubscriptionId,
        _: &[stripe::PriceId],
    ) -> Result<Vec<crate::domain::model::ProratedCharge>, CustomerError> {
        unimplemented!("not exercised by team service tests")
    }

    async fn price(
        &self,
        _: &stripe::PriceId,
    ) -> Result<crate::domain::model::PriceInfo, CustomerError> {
        unimplemented!("not exercised by team service tests")
    }

    async fn end_personal_subscriptions(
        &self,
        customer_id: &stripe::CustomerId,
    ) -> Result<Vec<stripe::SubscriptionId>, CustomerError> {
        if self.fail_end_personal {
            return Err(CustomerError::StorageLayerError(anyhow::anyhow!(
                "ending the personal plan failed"
            )));
        }
        self.ended_personal_calls
            .lock()
            .unwrap()
            .push(customer_id.to_string());
        Ok(std::mem::take(
            &mut *self.personal_subscriptions.lock().unwrap(),
        ))
    }

    fn cancel_subscription(
        &self,
        subscription_id: &stripe::SubscriptionId,
    ) -> impl Future<Output = Result<(), CustomerError>> + Send {
        self.journal
            .record(Step::CancelSubscription(subscription_id.to_string()));
        async { Ok(()) }
    }
}

// -- Recording ChannelService --

#[derive(Clone)]
struct RecordedCreateChannelCall {
    actor: Sender,
    actor_org_id: Option<i64>,
    request: CreateChannelRequest,
}

#[derive(Clone, Default)]
struct RecordingChannelService {
    create_calls: Arc<Mutex<Vec<RecordedCreateChannelCall>>>,
    auto_join_calls: Arc<Mutex<Vec<(uuid::Uuid, String)>>>,
    leave_calls: Arc<Mutex<Vec<(uuid::Uuid, String)>>>,
    restore_calls: Arc<Mutex<Vec<(String, Vec<uuid::Uuid>)>>>,
    ensure_dms_calls: Arc<Mutex<Vec<EnsureDms>>>,
    ensure_dms_summary: EnsureDmsSummary,
    leave_channel_ids: Vec<uuid::Uuid>,
    fail_create: bool,
    fail_auto_join: bool,
    fail_leave: bool,
    fail_restore: bool,
    fail_ensure_dms: bool,
}

impl ChannelService for RecordingChannelService {
    async fn set_channel_picture(
        &self,
        _access: channels::domain::ports::ChannelPictureAccess,
        _picture_id: Option<uuid::Uuid>,
    ) -> Result<(), channels::domain::ports::ChannelMutationErr> {
        unimplemented!("picture mutation is not used by this fixture")
    }

    fn get_channel_attachments(
        &self,
        _channel_id: uuid::Uuid,
        _query: Query<uuid::Uuid, CreatedAt, ()>,
        _limit: u16,
        _attachment_type: Option<ChannelAttachmentType>,
    ) -> impl Future<Output = Result<ChannelAttachmentsPage, ChannelMessagesErr>> + Send {
        async move { unimplemented!("not needed for team service tests") }
    }

    fn get_channel_participants(
        &self,
        _channel_id: uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<ChannelParticipant>, ChannelMessagesErr>> + Send {
        async move { unimplemented!("not needed for team service tests") }
    }

    fn get_attachment_references(
        &self,
        _entity_type: String,
        _entity_id: String,
        _user_id: String,
    ) -> impl Future<Output = Result<Vec<AttachmentEntityReference>, ChannelMessagesErr>> + Send
    {
        async move { unimplemented!("not needed for team service tests") }
    }

    async fn get_user_display_names(
        &self,
        _user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<std::collections::HashMap<MacroUserIdStr<'static>, String>, ChannelMessagesErr>
    {
        Ok(std::collections::HashMap::new())
    }

    fn create_channel(
        &self,
        actor: Sender,
        actor_org_id: Option<i64>,
        request: CreateChannelRequest,
    ) -> impl Future<Output = Result<CreateChannelResponse, ChannelMutationErr>> + Send {
        self.create_calls
            .lock()
            .unwrap()
            .push(RecordedCreateChannelCall {
                actor,
                actor_org_id,
                request,
            });
        let fail = self.fail_create;
        async move {
            if fail {
                Err(ChannelMutationErr::Repo(anyhow::anyhow!(
                    "create channel failed"
                )))
            } else {
                Ok(CreateChannelResponse {
                    id: uuid::Uuid::from_u128(3000).to_string(),
                })
            }
        }
    }

    fn auto_join_by_team_id(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), ChannelMutationErr>> + Send {
        self.auto_join_calls
            .lock()
            .unwrap()
            .push((*team_id, user_id.as_ref().to_string()));
        let fail = self.fail_auto_join;
        async move {
            if fail {
                Err(ChannelMutationErr::Repo(anyhow::anyhow!(
                    "auto-join channels failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn leave_by_team_id(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<uuid::Uuid>, ChannelMutationErr>> + Send {
        self.leave_calls
            .lock()
            .unwrap()
            .push((*team_id, user_id.as_ref().to_string()));
        let channel_ids = self.leave_channel_ids.clone();
        let fail = self.fail_leave;
        async move {
            if fail {
                Err(ChannelMutationErr::Repo(anyhow::anyhow!(
                    "leave channels failed"
                )))
            } else {
                Ok(channel_ids)
            }
        }
    }

    fn restore_by_channel_ids(
        &self,
        user_id: &MacroUserIdStr<'_>,
        channel_ids: &[uuid::Uuid],
    ) -> impl Future<Output = Result<(), ChannelMutationErr>> + Send {
        self.restore_calls
            .lock()
            .unwrap()
            .push((user_id.as_ref().to_string(), channel_ids.to_vec()));
        let fail = self.fail_restore;
        async move {
            if fail {
                Err(ChannelMutationErr::Repo(anyhow::anyhow!(
                    "restore channels failed"
                )))
            } else {
                Ok(())
            }
        }
    }

    fn ensure_dms(
        &self,
        command: EnsureDms,
    ) -> impl Future<Output = Result<EnsureDmsSummary, ChannelMutationErr>> + Send {
        self.ensure_dms_calls.lock().unwrap().push(command);
        let summary = self.ensure_dms_summary;
        let fail = self.fail_ensure_dms;
        async move {
            if fail {
                Err(ChannelMutationErr::Repo(anyhow::anyhow!(
                    "ensure direct messages failed"
                )))
            } else {
                Ok(summary)
            }
        }
    }
}

// -- Mock UserRolesAndPermissionsService --

#[derive(Clone, Default)]
struct MockUserRolesAndPermissionsService {
    upsert_calls: Arc<Mutex<Vec<(String, Vec<RoleId>)>>>,
    remove_calls: Arc<Mutex<Vec<(String, Vec<RoleId>)>>>,
    roles: Arc<Mutex<HashSet<RoleId>>>,
    fail_upsert: bool,
    fail_remove: bool,
    fail_get_roles: bool,
    role_removal_pause: Option<(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>)>,
}

impl UserRolesAndPermissionsService for MockUserRolesAndPermissionsService {
    fn get_user_roles(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<HashSet<RoleId>, UserRolesAndPermissionsError>> + Send {
        let fail = self.fail_get_roles;
        let roles = self.roles.lock().unwrap().clone();
        async move {
            if fail {
                Err(UserRolesAndPermissionsError::StorageLayerError(
                    anyhow::anyhow!("get roles failed"),
                ))
            } else {
                Ok(roles)
            }
        }
    }

    fn get_user_permissions(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<HashSet<PermissionId>, UserRolesAndPermissionsError>> + Send
    {
        async { unimplemented!() }
    }

    fn update_user_roles_and_permissions_for_subscription(
        &self,
        _: &MacroUserIdStr<'_>,
        _: roles_and_permissions::domain::model::SubscriptionStatus,
        _: roles_and_permissions::domain::model::ProductTier,
    ) -> impl Future<Output = Result<(), UserRolesAndPermissionsError>> + Send {
        async { unimplemented!() }
    }

    fn dangerous_upsert_roles_for_user(
        &self,
        user_id: &MacroUserIdStr<'_>,
        role_ids: non_empty::NonEmpty<&[RoleId]>,
    ) -> impl Future<Output = Result<(), UserRolesAndPermissionsError>> + Send {
        self.upsert_calls
            .lock()
            .unwrap()
            .push((user_id.as_ref().to_string(), role_ids.inner().to_vec()));
        let fail = self.fail_upsert;
        async move {
            if fail {
                Err(UserRolesAndPermissionsError::StorageLayerError(
                    anyhow::anyhow!("upsert roles failed"),
                ))
            } else {
                Ok(())
            }
        }
    }

    fn dangerous_remove_roles_from_user(
        &self,
        user_id: &MacroUserIdStr<'_>,
        role_ids: &non_empty::NonEmpty<&[RoleId]>,
    ) -> impl Future<Output = Result<(), UserRolesAndPermissionsError>> + Send {
        self.remove_calls
            .lock()
            .unwrap()
            .push((user_id.as_ref().to_string(), role_ids.inner().to_vec()));
        let fail = self.fail_remove;
        let pause = self.role_removal_pause.clone();
        async move {
            if let Some((entered, resume)) = pause {
                entered.notify_one();
                resume.notified().await;
            }
            if fail {
                Err(UserRolesAndPermissionsError::StorageLayerError(
                    anyhow::anyhow!("remove roles failed"),
                ))
            } else {
                Ok(())
            }
        }
    }
}

// -- Mock NotificationIngress --

/// A mock that fails on specific call indices (0-based).
/// For example, `fail_indices: {1}` means the second call will fail.
struct MockNotificationIngress {
    fail_indices: HashSet<usize>,
    call_count: AtomicUsize,
    /// Captured serialized snapshots of each request, in call order.
    recorded_requests: Mutex<Vec<serde_json::Value>>,
}

impl MockNotificationIngress {
    fn new(fail_indices: HashSet<usize>) -> Self {
        Self {
            fail_indices,
            call_count: AtomicUsize::new(0),
            recorded_requests: Mutex::new(Vec::new()),
        }
    }
}

impl NotificationIngress for MockNotificationIngress {
    fn send_notification<
        'a,
        T: Notification + Clone + 'static,
        U: serde::Serialize + Send + Sync + 'static,
    >(
        &'a self,
        req: SendNotificationRequest<'a, T, U>,
    ) -> impl Future<
        Output = Result<Option<NotificationResult<'a>>, rootcause::Report<SendNotificationError>>,
    > + Send {
        let index = self.call_count.fetch_add(1, Ordering::SeqCst);
        let should_fail = self.fail_indices.contains(&index);
        let snapshot = serde_json::to_value(&req).unwrap();
        self.recorded_requests.lock().unwrap().push(snapshot);
        async move {
            if should_fail {
                Err(rootcause::Report::new(SendNotificationError::Other))
            } else {
                Ok(None)
            }
        }
    }
}

// -- Mock TeamAnalytics --

#[derive(Clone)]
struct MockTeamAnalytics {
    events: Arc<Mutex<Vec<TeamAnalyticsEvent>>>,
    fail: bool,
}

impl MockTeamAnalytics {
    fn new(events: Arc<Mutex<Vec<TeamAnalyticsEvent>>>) -> Self {
        Self {
            events,
            fail: false,
        }
    }

    fn failing(events: Arc<Mutex<Vec<TeamAnalyticsEvent>>>) -> Self {
        Self { events, fail: true }
    }
}

impl TeamAnalytics for MockTeamAnalytics {
    type Err = String;

    fn track_team_event(
        &self,
        event: TeamAnalyticsEvent,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send {
        self.events.lock().unwrap().push(event);
        let fail = self.fail;
        async move {
            if fail {
                Err("analytics failed".to_string())
            } else {
                Ok(())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct PublishedTeamEvent {
    topic: &'static str,
    key: String,
    envelope: serde_json::Value,
}

#[derive(Clone, Default)]
struct RecordingEventBroker {
    events: Arc<Mutex<Vec<PublishedTeamEvent>>>,
    fail_scheduling: bool,
    journal: Journal,
}

impl RecordingEventBroker {
    fn failing() -> Self {
        Self {
            fail_scheduling: true,
            ..Self::default()
        }
    }

    fn events(&self) -> Vec<PublishedTeamEvent> {
        self.events.lock().unwrap().clone()
    }

    fn recorded_events(&self) -> Arc<Mutex<Vec<PublishedTeamEvent>>> {
        self.events.clone()
    }
}

impl MacroEventBroker for RecordingEventBroker {
    fn send_event<E: MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<tokio::task::JoinHandle<Result<(), EventBrokerError>>, EventBrokerError> {
        if self.fail_scheduling {
            return Err(EventBrokerError::Publish(
                "intentional scheduling failure".to_string(),
            ));
        }

        let published = PublishedTeamEvent {
            topic: event.topic(),
            key: event.key().to_string(),
            envelope: serde_json::to_value(event.event())?,
        };
        let event_type = published.envelope["event_type"]
            .as_str()
            .unwrap_or_default();
        self.journal.record(Step::Published(event_type.to_owned()));
        self.events.lock().unwrap().push(published);

        Ok(tokio::spawn(async { Ok(()) }))
    }
}

type ContactPair = (MacroUserIdStr<'static>, MacroUserIdStr<'static>);
type ContactBatches = Arc<Mutex<Vec<Vec<ContactPair>>>>;
/// One `directory_changed` call: (users, changed).
type DirectoryChange = (Vec<String>, Vec<String>);

#[derive(Clone, Default)]
struct RecordingContactsEnqueuer {
    batches: ContactBatches,
    directory_changes: Arc<Mutex<Vec<DirectoryChange>>>,
    fail: bool,
}

impl RecordingContactsEnqueuer {
    fn failing() -> Self {
        Self {
            fail: true,
            ..Default::default()
        }
    }
}

impl ContactsEnqueuer for RecordingContactsEnqueuer {
    type Err = &'static str;

    async fn enqueue_contact_connections(
        &self,
        connections: Vec<ContactPair>,
    ) -> Result<(), Self::Err> {
        self.batches.lock().unwrap().push(connections);
        if self.fail {
            Err("contacts enqueue failed")
        } else {
            Ok(())
        }
    }

    async fn directory_changed(
        &self,
        users: Vec<MacroUserIdStr<'static>>,
        changed: Vec<MacroUserIdStr<'static>>,
    ) -> Result<(), Self::Err> {
        let ids = |ids: Vec<MacroUserIdStr<'static>>| ids.iter().map(|id| id.to_string()).collect();
        self.directory_changes
            .lock()
            .unwrap()
            .push((ids(users), ids(changed)));
        if self.fail {
            Err("contacts enqueue failed")
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Default)]
struct RecordingOpenSeatRelease {
    releases: Arc<Mutex<Vec<(uuid::Uuid, MacroUserIdStr<'static>)>>>,
    plan_changes: Arc<Mutex<Vec<(String, Option<SeatPlan>, SeatPlan)>>>,
    published_before: Arc<Mutex<Vec<usize>>>,
    published: Arc<Mutex<Vec<PublishedTeamEvent>>>,
    fail: bool,
}

impl RecordingOpenSeatRelease {
    fn failing() -> Self {
        Self {
            fail: true,
            ..Self::default()
        }
    }

    fn releases(&self) -> Vec<(uuid::Uuid, MacroUserIdStr<'static>)> {
        self.releases.lock().unwrap().clone()
    }

    fn published_before(&self) -> Vec<usize> {
        self.published_before.lock().unwrap().clone()
    }
}

impl OpenSeatRelease for RecordingOpenSeatRelease {
    type Err = std::io::Error;

    async fn change_plan(
        &self,
        member: &MacroUserIdStr<'_>,
        change: crate::domain::open_seat_release::SeatPlanChange,
    ) -> Result<(), Self::Err> {
        if self.fail {
            return Err(std::io::Error::other("usage reset failed"));
        }
        self.plan_changes
            .lock()
            .unwrap()
            .push((member.to_string(), change.from, change.to));
        Ok(())
    }

    async fn release(
        &self,
        team_id: uuid::Uuid,
        member: &MacroUserIdStr<'_>,
    ) -> Result<(), Self::Err> {
        let published_before = self.published.lock().unwrap().len();
        self.published_before.lock().unwrap().push(published_before);
        self.releases
            .lock()
            .unwrap()
            .push((team_id, member.clone().into_owned()));
        if self.fail {
            Err(std::io::Error::other("open seat release failed"))
        } else {
            Ok(())
        }
    }
}

// -- Helpers --

fn make_invite(email: &str, invite_id: uuid::Uuid, team_id: uuid::Uuid) -> TeamInvite<'static> {
    TeamInvite {
        is_agent: false,
        team_id,
        team_invite_id: invite_id,
        email: Email::parse_from_str(email)
            .unwrap()
            .into_owned()
            .lowercase(),
    }
}

fn make_team_member(team_id: uuid::Uuid, user_id: &str, role: TeamRole) -> TeamMember<'static> {
    TeamMember {
        team_id,
        user_id: MacroUserIdStr::parse_from_str(user_id)
            .unwrap()
            .into_owned(),
        role,
        plan: SeatPlan::Premium,
    }
}

fn contact_connection_set(connections: &[ContactPair]) -> HashSet<(String, String)> {
    connections
        .iter()
        .map(|(user_id, teammate_id)| {
            (
                user_id.as_ref().to_string(),
                teammate_id.as_ref().to_string(),
            )
        })
        .collect()
}

fn make_accepted_invite(
    team_id: uuid::Uuid,
    invite_id: uuid::Uuid,
    user_id: &MacroUserIdStr<'_>,
) -> AcceptedTeamInvite<'static> {
    AcceptedTeamInvite {
        member: TeamMember {
            team_id,
            user_id: user_id.clone().into_owned(),
            role: TeamRole::Member,
            plan: SeatPlan::Premium,
        },
        invite: TeamInviteSnapshot {
            id: invite_id,
            team_id,
            email: Email::parse_from_str(user_id.email_part().as_ref())
                .unwrap()
                .into_owned()
                .lowercase(),
            team_role: TeamRole::Member,
            invited_by: MacroUserIdStr::parse_from_str("macro|owner@example.com")
                .unwrap()
                .into_owned(),
            created_at: chrono::Utc::now(),
            last_sent_at: chrono::Utc::now(),
            is_agent: false,
        },
    }
}

fn make_enterprise_join_team_repository(
    team_id: uuid::Uuid,
    invite_id: uuid::Uuid,
    user_id: &MacroUserIdStr<'_>,
) -> MockTeamRepository {
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let mut team_repository =
        MockTeamRepository::new(Vec::new(), "Enterprise Team", mark_sent_calls)
            .with_enterprise(true);
    team_repository.team_payment_status = false;
    team_repository.team_subscription_id = Some("sub_enterprise_sentinel".parse().unwrap());
    team_repository.accepted_invite = Some(make_accepted_invite(team_id, invite_id, user_id));
    team_repository
}

fn make_enterprise_domain_join_team_repository(
    team_id: uuid::Uuid,
    user_id: &MacroUserIdStr<'_>,
) -> MockTeamRepository {
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let member = TeamMember {
        team_id,
        user_id: user_id.clone().into_owned(),
        role: TeamRole::Member,
        plan: SeatPlan::Premium,
    };
    let mut team_repository =
        MockTeamRepository::new(Vec::new(), "Enterprise Team", mark_sent_calls)
            .with_enterprise(true);
    team_repository.team_id_for_domain = Some(team_id);
    team_repository.team_payment_status = false;
    team_repository.team_subscription_id = Some("sub_enterprise_sentinel".parse().unwrap());
    team_repository.stripe_customer_id = Some("cus_enterprise_sentinel".parse().unwrap());
    team_repository.add_user_to_team_result = Some(member.clone());
    team_repository.removed_member = Some(member);
    team_repository
}

fn make_enterprise_remove_user_repository(
    team_id: uuid::Uuid,
    user_id: &MacroUserIdStr<'_>,
    role: TeamRole,
) -> MockTeamRepository {
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let team = Team::new(
        team_id,
        "Enterprise Team".to_string(),
        "ENTERPRISE_TEAM".to_string(),
        owner_id.into_owned(),
        false,
        true,
    );
    let mut team_repository =
        MockTeamRepository::new(Vec::new(), "Enterprise Team", mark_sent_calls)
            .with_enterprise(true)
            .with_team(team);
    team_repository.team_payment_status = false;
    team_repository.stripe_customer_id = Some("cus_enterprise_sentinel".parse().unwrap());
    team_repository.removed_member = Some(TeamMember {
        team_id,
        user_id: user_id.clone().into_owned(),
        role,
        plan: SeatPlan::Premium,
    });
    team_repository
}

fn assert_no_enterprise_join_team_billing_calls(
    team_repository: &MockTeamRepository,
    customer_repository: &MockCustomerRepository,
) {
    assert_eq!(
        *team_repository
            .team_payment_status_lookup_calls
            .lock()
            .unwrap(),
        0
    );
    assert_eq!(
        *team_repository
            .team_subscription_id_lookup_calls
            .lock()
            .unwrap(),
        0
    );
    // The joiner's own Stripe customer may still be read, to end a
    // personal plan; the team's billing is never touched.
    assert!(
        team_repository
            .subscription_update_calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(
        team_repository
            .payment_update_calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        *customer_repository
            .subscription_lookup_calls
            .lock()
            .unwrap(),
        0
    );
    assert!(customer_repository.convert_calls.lock().unwrap().is_empty());
    assert!(
        customer_repository
            .increment_calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(
        customer_repository
            .decrement_calls
            .lock()
            .unwrap()
            .is_empty()
    );
}

/// `roster_reads` counts `get_team_by_id`: billing never reads the team, but a
/// completed removal reads the remaining roster once for the directory change.
fn assert_no_enterprise_remove_user_billing_calls(
    team_repository: &MockTeamRepository,
    customer_repository: &MockCustomerRepository,
    roster_reads: usize,
) {
    assert_no_enterprise_join_team_billing_calls(team_repository, customer_repository);
    assert_eq!(
        *team_repository.get_team_by_id_calls.lock().unwrap(),
        roster_reads
    );
}

fn build_service(
    invites: Vec<TeamInvite<'static>>,
    fail_indices: HashSet<usize>,
    mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>>,
) -> (impl TeamService, Arc<MockNotificationIngress>) {
    let team_repo = MockTeamRepository::new(invites, "Test Team", mark_sent_calls);
    let notification_ingress = Arc::new(MockNotificationIngress::new(fail_indices));
    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        notification_ingress.clone(),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );
    (service, notification_ingress)
}

fn build_service_with_event_broker(
    team_repo: MockTeamRepository,
    event_broker: RecordingEventBroker,
) -> impl TeamService {
    TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker)
}

fn build_service_with_analytics(
    team_repo: MockTeamRepository,
    customer_repo: MockCustomerRepository,
    channels_repo: RecordingChannelService,
    roles_service: MockUserRolesAndPermissionsService,
    team_analytics: MockTeamAnalytics,
) -> impl TeamService {
    TeamServiceImpl::new_with_analytics(
        team_repo,
        customer_repo,
        channels_repo,
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
        team_analytics,
    )
}

// -- Tests --

#[tokio::test]
async fn event_broker_can_be_replaced_and_is_preserved_by_service_reconstruction() {
    let team_id = uuid::Uuid::from_u128(6000);
    let event = TeamMacroEvent::created(TeamCreatedMetadata {
        team_id,
        name: "Event Team".to_string(),
        slug: "EVENT_TEAM".to_string(),
        owner: MacroUserIdStr::parse_from_str("macro|owner@example.com")
            .unwrap()
            .into_owned(),
        enterprise: false,
        paid: false,
        auto_join_domain: None,
    });
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let default_service = TeamServiceImpl::new(
        MockTeamRepository::new(Vec::new(), "Event Team", mark_sent_calls),
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    default_service.publish_team_event(&event);

    let recording_broker = RecordingEventBroker::default();
    let service = default_service
        .with_event_broker(recording_broker.clone())
        .with_contacts_enqueuer(RecordingContactsEnqueuer::default());
    service.clone().publish_team_event(&event);

    let events = recording_broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].topic, "macro.teams");
    assert_eq!(events[0].key, team_id.to_string());
    assert_eq!(events[0].envelope["event_type"], "team.created");
    assert_eq!(
        events[0].envelope["metadata"]["team_id"],
        team_id.to_string()
    );

    service
        .with_event_broker(RecordingEventBroker::failing())
        .publish_team_event(&event);

    let analytics_service = TeamServiceImpl::new_with_analytics(
        MockTeamRepository::new(Vec::new(), "Event Team", Arc::new(Mutex::new(Vec::new()))),
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(Arc::new(Mutex::new(Vec::new()))),
    );
    analytics_service.publish_team_event(&event);
}

#[tokio::test]
async fn team_event_create_publishes_actual_domain_and_billing_flags() {
    let owner = MacroUserIdStr::parse_from_str("macro|owner@corporate.test").unwrap();
    let team_id = uuid::Uuid::from_u128(6100);
    let mut team_repository = MockTeamRepository::new(
        Vec::new(),
        "Enterprise Team",
        Arc::new(Mutex::new(Vec::new())),
    );
    team_repository.created_team = Team::new(
        team_id,
        "Enterprise Team".to_string(),
        "ENTERPRISE_TEAM".to_string(),
        owner.clone().into_owned(),
        false,
        true,
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_service_with_event_broker(team_repository, event_broker.clone());
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();

    service
        .create_team(&owner, "Enterprise Team", Some(&subscription_id), true)
        .await
        .unwrap();

    let events = event_broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.created");
    let metadata = &events[0].envelope["metadata"];
    assert_eq!(metadata["team_id"], team_id.to_string());
    assert_eq!(metadata["enterprise"], true);
    assert_eq!(metadata["paid"], true);
    // The owner's own work domain, stored with the team.
    assert_eq!(metadata["auto_join_domain"], "corporate.test");
}

#[tokio::test]
async fn team_event_create_generic_domain_is_unpaid_without_auto_join() {
    let owner = MacroUserIdStr::parse_from_str("macro|owner@gmail.com").unwrap();
    let team_repository = MockTeamRepository::new(
        Vec::new(),
        "Personal Team",
        Arc::new(Mutex::new(Vec::new())),
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_service_with_event_broker(team_repository, event_broker.clone());

    service
        .create_team(&owner, "Personal Team", None, true)
        .await
        .unwrap();

    let events = event_broker.events();
    assert_eq!(events.len(), 1);
    let metadata = &events[0].envelope["metadata"];
    assert_eq!(metadata["enterprise"], false);
    assert_eq!(metadata["paid"], false);
    assert!(metadata["auto_join_domain"].is_null());
}

#[tokio::test]
async fn team_event_create_failure_emits_nothing_and_broker_failure_is_swallowed() {
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mut team_repository =
        MockTeamRepository::new(Vec::new(), "Failed Team", Arc::new(Mutex::new(Vec::new())));
    team_repository.fail_github_installation_move = true;
    let event_broker = RecordingEventBroker::default();
    let service = build_service_with_event_broker(team_repository, event_broker.clone());

    assert!(
        service
            .create_team(&owner, "Failed Team", None, true)
            .await
            .is_err()
    );
    assert!(event_broker.events().is_empty());

    let team_repository = MockTeamRepository::new(
        Vec::new(),
        "Successful Team",
        Arc::new(Mutex::new(Vec::new())),
    );
    let service = build_service_with_event_broker(team_repository, RecordingEventBroker::failing());
    assert!(
        service
            .create_team(&owner, "Successful Team", None, true)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn invite_team_event_is_published_only_for_new_lowercase_email() {
    let team_id = uuid::Uuid::from_u128(6110);
    let new_invite_id = uuid::Uuid::from_u128(6111);
    let existing_invite_id = uuid::Uuid::from_u128(6112);
    let inviter = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let mut team_repository = MockTeamRepository::new(
        vec![
            make_invite("new@example.com", new_invite_id, team_id),
            make_invite("existing@example.com", existing_invite_id, team_id),
        ],
        "Invite Team",
        Arc::new(Mutex::new(Vec::new())),
    );
    team_repository.new_invite_emails = Some(vec!["new@example.com".to_string()]);
    let event_broker = RecordingEventBroker::default();
    let service = build_service_with_event_broker(team_repository, event_broker.clone());
    let emails = vec![
        Email::parse_from_str("NEW@EXAMPLE.COM")
            .unwrap()
            .lowercase(),
        Email::parse_from_str("existing@example.com")
            .unwrap()
            .lowercase(),
    ];

    service
        .invite_users_to_team(
            test_team_receipt::<MemberTeamRole>(team_id, &inviter),
            non_empty::NonEmpty::new(emails.as_slice()).unwrap(),
            false,
        )
        .await
        .unwrap();

    let events = event_broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.invite_created");
    let metadata = &events[0].envelope["metadata"];
    assert_eq!(metadata["invite_id"], new_invite_id.to_string());
    assert_eq!(metadata["email"], "new@example.com");
    assert_eq!(metadata["invited_by"], inviter.as_ref());
    assert_eq!(metadata["team_name"], "Invite Team");
}

#[tokio::test]
async fn invite_team_event_repository_failure_emits_nothing_and_broker_failure_is_swallowed() {
    let team_id = uuid::Uuid::from_u128(6115);
    let invite_id = uuid::Uuid::from_u128(6116);
    let inviter = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let email = Email::parse_from_str("member@example.com")
        .unwrap()
        .lowercase();
    let emails = [email];
    let mut team_repository = MockTeamRepository::new(
        vec![make_invite("member@example.com", invite_id, team_id)],
        "Invite Team",
        Arc::new(Mutex::new(Vec::new())),
    );
    team_repository.fail_invite_users_to_team = true;
    let event_broker = RecordingEventBroker::default();
    let service = build_service_with_event_broker(team_repository, event_broker.clone());

    assert!(
        service
            .invite_users_to_team(
                test_team_receipt::<MemberTeamRole>(team_id, &inviter),
                non_empty::NonEmpty::new(emails.as_slice()).unwrap(),
                false,
            )
            .await
            .is_err()
    );
    assert!(event_broker.events().is_empty());

    let team_repository = MockTeamRepository::new(
        vec![make_invite("member@example.com", invite_id, team_id)],
        "Invite Team",
        Arc::new(Mutex::new(Vec::new())),
    );
    let service = build_service_with_event_broker(team_repository, RecordingEventBroker::failing());
    assert!(
        service
            .invite_users_to_team(
                test_team_receipt::<MemberTeamRole>(team_id, &inviter),
                non_empty::NonEmpty::new(emails.as_slice()).unwrap(),
                false,
            )
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn invite_team_event_rejected_and_revoked_payloads_follow_successful_deletion() {
    let team_id = uuid::Uuid::from_u128(6120);
    let invite_id = uuid::Uuid::from_u128(6121);
    let invite = make_invite("member@example.com", invite_id, team_id);
    let recipient = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mut team_repository =
        MockTeamRepository::new(Vec::new(), "Invite Team", Arc::new(Mutex::new(Vec::new())));
    team_repository.invite_by_id = Some(invite.clone());
    let event_broker = RecordingEventBroker::default();
    let service = build_service_with_event_broker(team_repository, event_broker.clone());

    service
        .reject_invitation(&recipient, &invite_id)
        .await
        .unwrap();

    let events = event_broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.invite_rejected");
    assert_eq!(
        events[0].envelope["metadata"]["email"],
        "member@example.com"
    );
    assert_eq!(
        events[0].envelope["metadata"]["actor_user_id"],
        recipient.as_ref()
    );

    let admin = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let mut team_repository =
        MockTeamRepository::new(Vec::new(), "Invite Team", Arc::new(Mutex::new(Vec::new())));
    team_repository.invite_by_id = Some(invite);
    let event_broker = RecordingEventBroker::default();
    let service = build_service_with_event_broker(team_repository, event_broker.clone());

    service
        .delete_team_invite(
            test_team_receipt::<AdminTeamRole>(team_id, &admin),
            &invite_id,
        )
        .await
        .unwrap();

    let events = event_broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.invite_revoked");
    assert_eq!(
        events[0].envelope["metadata"]["actor_user_id"],
        admin.as_ref()
    );
}

#[tokio::test]
async fn invite_team_event_deletion_failure_emits_nothing() {
    let team_id = uuid::Uuid::from_u128(6130);
    let invite_id = uuid::Uuid::from_u128(6131);
    let admin = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let mut team_repository =
        MockTeamRepository::new(Vec::new(), "Invite Team", Arc::new(Mutex::new(Vec::new())));
    team_repository.invite_by_id = Some(make_invite("member@example.com", invite_id, team_id));
    team_repository.fail_delete_invite = true;
    let event_broker = RecordingEventBroker::default();
    let service = build_service_with_event_broker(team_repository, event_broker.clone());

    assert!(
        service
            .delete_team_invite(
                test_team_receipt::<AdminTeamRole>(team_id, &admin),
                &invite_id,
            )
            .await
            .is_err()
    );
    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn team_payment_revoke_removes_exact_premium_roles_from_members() {
    let team_id = uuid::Uuid::from_u128(5000);
    let members = vec![
        make_team_member(team_id, "macro|member-one@example.com", TeamRole::Member),
        make_team_member(team_id, "macro|member-two@example.com", TeamRole::Admin),
    ];
    let expected_roles = vec![
        RoleId::TeamSubscriber,
        RoleId::SubOpus,
        RoleId::SubBusiness,
        RoleId::SubMax,
    ];
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls)
        .with_team_members(members);
    let roles_service = MockUserRolesAndPermissionsService::default();
    let remove_role_calls = roles_service.remove_calls.clone();
    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    service
        .revoke_permissions_for_team_members(&team_id)
        .await
        .unwrap();

    assert_eq!(
        *remove_role_calls.lock().unwrap(),
        vec![
            (
                "macro|member-one@example.com".to_string(),
                expected_roles.clone(),
            ),
            ("macro|member-two@example.com".to_string(), expected_roles),
            (
                "macro|owner@example.com".to_string(),
                vec![RoleId::ProfessionalSubscriber],
            ),
        ]
    );
}

/// A team that took over its owner's personal subscription, as team creation does.
fn team_on_owner_subscription(team_id: uuid::Uuid) -> MockTeamRepository {
    let mut team = MockTeamRepository::new(Vec::new(), "Lapsed Team", Default::default())
        .with_team_members(vec![
            make_team_member(team_id, "macro|owner@example.com", TeamRole::Owner),
            make_team_member(team_id, "macro|member@example.com", TeamRole::Member),
        ]);
    team.team_subscription_id = Some("sub_team".parse().unwrap());
    team.stripe_customer_id = Some("cus_owner".parse().unwrap());
    team
}

#[tokio::test]
async fn team_payment_revoke_removes_owner_personal_pro_role_without_live_subscription() {
    let team_id = uuid::Uuid::from_u128(5002);
    let no_customer = MockTeamRepository {
        stripe_customer_id: None,
        ..team_on_owner_subscription(team_id)
    };
    let cases = [
        // The team's subscription has lapsed and nothing else is live.
        (
            team_on_owner_subscription(team_id),
            MockCustomerRepository {
                no_active_subscription: true,
                ..Default::default()
            },
        ),
        (no_customer, MockCustomerRepository::default()),
    ];
    for (team, customer) in cases {
        let roles = MockUserRolesAndPermissionsService::default();
        let removals = roles.remove_calls.clone();
        let service = build_member_plan_service(team, customer, roles);

        service
            .revoke_permissions_for_team_members(&team_id)
            .await
            .unwrap();

        let member_roles = team_member_roles_to_remove();
        assert_eq!(
            *removals.lock().unwrap(),
            vec![
                ("macro|owner@example.com".to_string(), member_roles.clone()),
                ("macro|member@example.com".to_string(), member_roles),
                (
                    "macro|owner@example.com".to_string(),
                    vec![RoleId::ProfessionalSubscriber],
                ),
            ]
        );
    }
}

#[tokio::test]
async fn team_payment_revoke_keeps_owner_personal_pro_role_while_a_subscription_is_live() {
    let team_id = uuid::Uuid::from_u128(5003);
    // Another subscription pays for Pro, or the team's own is live again and
    // this lapse event arrived late.
    for live in ["sub_personal", "sub_team"] {
        let customer = MockCustomerRepository {
            subscription_id: live.parse().unwrap(),
            ..Default::default()
        };
        let roles = MockUserRolesAndPermissionsService::default();
        let removals = roles.remove_calls.clone();
        let service =
            build_member_plan_service(team_on_owner_subscription(team_id), customer, roles);

        service
            .revoke_permissions_for_team_members(&team_id)
            .await
            .unwrap();

        let removals = removals.lock().unwrap();
        assert_eq!(removals.len(), 2);
        assert!(
            removals
                .iter()
                .all(|(_, roles)| !roles.contains(&RoleId::ProfessionalSubscriber))
        );
    }
}

#[tokio::test]
async fn team_payment_revoke_fails_for_retry_when_owner_subscription_lookup_fails() {
    let team_id = uuid::Uuid::from_u128(5004);
    let customer = MockCustomerRepository {
        fail_subscription_lookup: true,
        ..Default::default()
    };
    let roles = MockUserRolesAndPermissionsService::default();
    let removals = roles.remove_calls.clone();
    let service = build_member_plan_service(team_on_owner_subscription(team_id), customer, roles);

    let result = service.revoke_permissions_for_team_members(&team_id).await;

    assert!(matches!(
        result,
        Err(RevokePermissionsForTeamMembersError::TeamError(_))
    ));
    // Member roles are already gone; the webhook retry removes them again harmlessly.
    let removals = removals.lock().unwrap();
    assert_eq!(removals.len(), 2);
    assert!(
        removals
            .iter()
            .all(|(_, roles)| !roles.contains(&RoleId::ProfessionalSubscriber))
    );
}

#[tokio::test]
async fn team_payment_restore_adds_exact_premium_roles_to_members() {
    let team_id = uuid::Uuid::from_u128(5001);
    let members = vec![
        make_team_member(team_id, "macro|member-one@example.com", TeamRole::Member),
        make_team_member(team_id, "macro|member-two@example.com", TeamRole::Admin),
    ];
    let expected_roles = vec![RoleId::TeamSubscriber, RoleId::SubOpus];
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls)
        .with_team_members(members);
    let roles_service = MockUserRolesAndPermissionsService::default();
    let upsert_role_calls = roles_service.upsert_calls.clone();
    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    service
        .restore_permissions_for_team_members(&team_id, None)
        .await
        .unwrap();

    assert_eq!(
        *upsert_role_calls.lock().unwrap(),
        vec![
            (
                "macro|member-one@example.com".to_string(),
                expected_roles.clone(),
            ),
            ("macro|member-two@example.com".to_string(), expected_roles),
        ]
    );
}

fn build_member_plan_service(
    team_repo: MockTeamRepository,
    customer_repo: MockCustomerRepository,
    roles_service: MockUserRolesAndPermissionsService,
) -> TeamServiceImpl<
    MockTeamRepository,
    MockCustomerRepository,
    RecordingChannelService,
    MockUserRolesAndPermissionsService,
    MockNotificationIngress,
    NoOpCrmEnqueuer,
    NoOpTeamCrmSettingsRepository,
> {
    TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
}

#[tokio::test]
async fn team_subscription_activation_passes_free_to_paid_upgrades_to_billing() {
    for plan in [SeatPlan::Premium, SeatPlan::Max] {
        let team_id = uuid::Uuid::from_u128(5110);
        let member_id = "macro|free-member@example.com";
        let member = TeamMember {
            plan,
            ..make_team_member(team_id, member_id, TeamRole::Member)
        };
        let repo = MockTeamRepository::new(Vec::new(), "Test Team", Default::default())
            .with_team_members(vec![member]);
        let roles = MockUserRolesAndPermissionsService::default();
        let upserts = roles.upsert_calls.clone();
        let billing = RecordingOpenSeatRelease::default();
        let service = build_member_plan_service(repo, MockCustomerRepository::default(), roles)
            .with_open_seat_release(billing.clone());
        let at = chrono::Utc::now();
        service
            .restore_permissions_for_team_members(
                &team_id,
                Some(SubscriptionStart {
                    at,
                    period_start: at - chrono::Duration::seconds(1),
                    period_end: at + chrono::Duration::days(30),
                }),
            )
            .await
            .unwrap();
        assert_eq!(
            *billing.plan_changes.lock().unwrap(),
            vec![(member_id.to_string(), None, plan)]
        );
        assert_eq!(upserts.lock().unwrap().len(), 1);
        // Restoring payment on a later renewal does not replenish usage.
        service
            .restore_permissions_for_team_members(&team_id, None)
            .await
            .unwrap();
        assert_eq!(billing.plan_changes.lock().unwrap().len(), 1);
    }
}

fn activation_start() -> SubscriptionStart {
    let at = chrono::Utc::now();
    SubscriptionStart {
        at,
        period_start: at - chrono::Duration::seconds(1),
        period_end: at + chrono::Duration::days(30),
    }
}

/// A free team of an owner, two members and an agent teammate, now bound to
/// a subscription its owner bought.
fn free_team_upgrading(team_id: uuid::Uuid) -> MockTeamRepository {
    let mut team = MockTeamRepository::new(Vec::new(), "Upgrading Team", Default::default())
        .with_team_members(vec![
            make_team_member(team_id, "macro|owner@example.com", TeamRole::Owner),
            make_team_member(team_id, "macro|member-one@example.com", TeamRole::Member),
            make_team_member(team_id, "macro|member-two@example.com", TeamRole::Admin),
            make_team_member(team_id, "macro|agent@example.com", TeamRole::Member),
        ]);
    team.seat_included_members = vec!["macro|agent@example.com".to_string()];
    team.team_subscription_id = Some("sub_team".parse().unwrap());
    team
}

#[tokio::test]
async fn team_activation_bills_every_member_on_the_purchased_plan() {
    let team_id = uuid::Uuid::from_u128(5112);
    let repo = free_team_upgrading(team_id);
    let plan_patches = repo.patch_team_member_plan_calls.clone();
    // The owner checked out one Business seat; the members were free.
    let customer = MockCustomerRepository::billing([(SeatPlan::Business, 1)]);
    let seat_sets = customer.set_seat_count_calls.clone();
    let roles = MockUserRolesAndPermissionsService::default();
    let upserts = roles.upsert_calls.clone();
    let billing = RecordingOpenSeatRelease::default();
    let service =
        build_member_plan_service(repo, customer, roles).with_open_seat_release(billing.clone());

    service
        .restore_permissions_for_team_members(&team_id, Some(activation_start()))
        .await
        .unwrap();

    assert_eq!(
        *seat_sets.lock().unwrap(),
        vec![("sub_team".to_string(), SeatPlan::Business, 3)]
    );
    let billed = [
        "macro|owner@example.com",
        "macro|member-one@example.com",
        "macro|member-two@example.com",
    ];
    assert_eq!(
        *plan_patches.lock().unwrap(),
        billed
            .iter()
            .map(|user| (team_id, user.to_string(), SeatPlan::Business))
            .collect::<Vec<_>>()
    );
    // Every billed member starts on Business; the agent keeps its own seat.
    let changes = billing.plan_changes.lock().unwrap();
    for user in billed {
        assert!(changes.contains(&(user.to_string(), None, SeatPlan::Business)));
    }
    assert!(changes.contains(&(
        "macro|agent@example.com".to_string(),
        None,
        SeatPlan::Premium
    )));
    for (user, roles) in upserts.lock().unwrap().iter() {
        let expected = if billed.contains(&user.as_str()) {
            team_member_roles_to_add(SeatPlan::Business)
        } else {
            team_member_roles_to_add(SeatPlan::Premium)
        };
        assert_eq!(*roles, expected, "{user}");
    }
}

#[tokio::test]
async fn team_activation_retry_leaves_seats_it_already_billed() {
    let team_id = uuid::Uuid::from_u128(5113);
    let customer = MockCustomerRepository::billing([(SeatPlan::Premium, 1)]);
    let seat_counts = customer.seat_counts.clone();
    let service = build_member_plan_service(
        free_team_upgrading(team_id),
        customer,
        MockUserRolesAndPermissionsService::default(),
    );

    for _ in 0..2 {
        service
            .restore_permissions_for_team_members(&team_id, Some(activation_start()))
            .await
            .unwrap();
    }

    assert_eq!(
        *seat_counts.lock().unwrap(),
        BTreeMap::from([(SeatPlan::Premium, 3)])
    );
}

#[tokio::test]
async fn team_payment_restore_after_activation_changes_no_seats() {
    let team_id = uuid::Uuid::from_u128(5114);
    let customer = MockCustomerRepository::billing([(SeatPlan::Premium, 1)]);
    let seat_sets = customer.set_seat_count_calls.clone();
    let service = build_member_plan_service(
        free_team_upgrading(team_id),
        customer,
        MockUserRolesAndPermissionsService::default(),
    );

    // A renewal or a recovered payment is not a new subscription.
    service
        .restore_permissions_for_team_members(&team_id, None)
        .await
        .unwrap();

    assert!(seat_sets.lock().unwrap().is_empty());
}

#[tokio::test]
async fn team_activation_leaves_a_subscription_split_across_plans() {
    let team_id = uuid::Uuid::from_u128(5115);
    let repo = free_team_upgrading(team_id);
    let plan_patches = repo.patch_team_member_plan_calls.clone();
    let customer =
        MockCustomerRepository::billing([(SeatPlan::Premium, 2), (SeatPlan::Business, 1)]);
    let seat_sets = customer.set_seat_count_calls.clone();
    let service = build_member_plan_service(
        repo,
        customer,
        MockUserRolesAndPermissionsService::default(),
    );

    service
        .restore_permissions_for_team_members(&team_id, Some(activation_start()))
        .await
        .unwrap();

    assert!(seat_sets.lock().unwrap().is_empty());
    assert!(plan_patches.lock().unwrap().is_empty());
}

#[tokio::test]
async fn billable_seat_count_counts_every_member_but_included_seats() {
    let team_id = uuid::Uuid::from_u128(5116);
    let service = build_member_plan_service(
        free_team_upgrading(team_id),
        MockCustomerRepository::default(),
        MockUserRolesAndPermissionsService::default(),
    );

    assert_eq!(service.billable_seat_count(&team_id).await.unwrap(), 3);
}

#[tokio::test]
async fn failed_initial_usage_reset_keeps_free_roles_for_webhook_retry() {
    let team_id = uuid::Uuid::from_u128(5111);
    let repo = MockTeamRepository::new(Vec::new(), "Test Team", Default::default())
        .with_team_members(vec![make_team_member(
            team_id,
            "macro|free@example.com",
            TeamRole::Member,
        )]);
    let roles = MockUserRolesAndPermissionsService::default();
    let upserts = roles.upsert_calls.clone();
    let service = build_member_plan_service(repo, MockCustomerRepository::default(), roles)
        .with_open_seat_release(RecordingOpenSeatRelease::failing());
    let at = chrono::Utc::now();
    let error = service
        .restore_permissions_for_team_members(
            &team_id,
            Some(SubscriptionStart {
                at,
                period_start: at - chrono::Duration::seconds(1),
                period_end: at + chrono::Duration::days(30),
            }),
        )
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        RestorePermissionsForTeamMembersError::UsageReset(_)
    ));
    assert!(upserts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn set_team_member_plan_defers_max_to_business_with_its_source_plan() {
    let team_id = uuid::Uuid::from_u128(5101);
    let admin_id = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let member_id = "macro|member@example.com";
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let member = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, member_id, TeamRole::Member)
    };
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls)
        .with_team_members(vec![member]);
    team_repo.team_subscription_id = Some("sub_team".parse().unwrap());
    let plan_calls = team_repo.patch_team_member_plan_calls.clone();
    let customer_repo = MockCustomerRepository::default();
    let move_calls = customer_repo.move_seat_calls.clone();
    let scheduled = customer_repo.schedule_calls.clone();
    let service = build_member_plan_service(
        team_repo,
        customer_repo,
        MockUserRolesAndPermissionsService::default(),
    );

    let member = service
        .set_team_member_plan(
            test_team_receipt::<AdminTeamRole>(team_id, &admin_id),
            &MacroUserIdStr::parse_from_str(member_id).unwrap(),
            SeatPlan::Business,
        )
        .await
        .unwrap();

    assert_eq!(member.plan, SeatPlan::Max);
    assert!(move_calls.lock().unwrap().is_empty());
    assert!(plan_calls.lock().unwrap().is_empty());
    assert_eq!(
        *scheduled.lock().unwrap(),
        vec![(
            "sub_team".to_string(),
            member_id.to_string(),
            Some(SeatDowngrade {
                from: SeatPlan::Max,
                to: SeatPlan::Business,
            })
        )]
    );
}

#[tokio::test]
async fn set_team_member_plan_moves_premium_to_business_now() {
    let team_id = uuid::Uuid::from_u128(5102);
    let admin_id = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let member_id = "macro|member@example.com";
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls)
        .with_team_members(vec![make_team_member(team_id, member_id, TeamRole::Member)]);
    team_repo.team_subscription_id = Some("sub_team".parse().unwrap());
    let plan_calls = team_repo.patch_team_member_plan_calls.clone();
    let customer_repo = MockCustomerRepository::default();
    let move_calls = customer_repo.move_seat_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let upsert_calls = roles_service.upsert_calls.clone();
    let service = build_member_plan_service(team_repo, customer_repo, roles_service);

    let member = service
        .set_team_member_plan(
            test_team_receipt::<AdminTeamRole>(team_id, &admin_id),
            &MacroUserIdStr::parse_from_str(member_id).unwrap(),
            SeatPlan::Business,
        )
        .await
        .unwrap();

    assert_eq!(member.plan, SeatPlan::Business);
    assert_eq!(
        *move_calls.lock().unwrap(),
        vec![(
            "sub_team".to_string(),
            SeatPlan::Premium,
            SeatPlan::Business
        )]
    );
    assert_eq!(
        *plan_calls.lock().unwrap(),
        vec![(team_id, member_id.to_string(), SeatPlan::Business)]
    );
    assert_eq!(
        *upsert_calls.lock().unwrap(),
        vec![(
            member_id.to_string(),
            vec![RoleId::TeamSubscriber, RoleId::SubBusiness]
        )]
    );
}

#[tokio::test]
async fn set_team_member_plan_defers_max_downgrade_and_keep_max_cancels_it() {
    let team_id = uuid::Uuid::from_u128(5100);
    let admin_id = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let member_id = "macro|member@example.com";
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let member = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, member_id, TeamRole::Member)
    };
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls)
        .with_team_members(vec![member]);
    team_repo.team_subscription_id = Some("sub_team".parse().unwrap());
    let plan_calls = team_repo.patch_team_member_plan_calls.clone();
    let customer_repo = MockCustomerRepository::default();
    let move_calls = customer_repo.move_seat_calls.clone();
    let scheduled = customer_repo.schedule_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let upsert_calls = roles_service.upsert_calls.clone();
    let remove_calls = roles_service.remove_calls.clone();
    let service = build_member_plan_service(team_repo, customer_repo, roles_service);

    let member = service
        .set_team_member_plan(
            test_team_receipt::<AdminTeamRole>(team_id, &admin_id),
            &MacroUserIdStr::parse_from_str(member_id).unwrap(),
            SeatPlan::Premium,
        )
        .await
        .unwrap();

    assert_eq!(member.plan, SeatPlan::Max);
    assert!(move_calls.lock().unwrap().is_empty());
    assert!(plan_calls.lock().unwrap().is_empty());
    assert!(upsert_calls.lock().unwrap().is_empty());
    assert!(remove_calls.lock().unwrap().is_empty());
    assert_eq!(
        *scheduled.lock().unwrap(),
        vec![(
            "sub_team".to_string(),
            member_id.to_string(),
            Some(SeatDowngrade {
                from: SeatPlan::Max,
                to: SeatPlan::Premium,
            })
        )]
    );
    service
        .set_team_member_plan(
            test_team_receipt::<AdminTeamRole>(team_id, &admin_id),
            &MacroUserIdStr::parse_from_str(member_id).unwrap(),
            SeatPlan::Max,
        )
        .await
        .unwrap();
    assert_eq!(scheduled.lock().unwrap().last().unwrap().2, None);
    assert!(move_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn set_team_member_plan_is_a_no_op_when_already_on_plan() {
    let team_id = uuid::Uuid::from_u128(5101);
    let admin_id = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let member_id = "macro|member@example.com";
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let member = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, member_id, TeamRole::Member)
    };
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls)
        .with_team_members(vec![member]);
    team_repo.team_subscription_id = Some("sub_team".parse().unwrap());
    let plan_calls = team_repo.patch_team_member_plan_calls.clone();
    let customer_repo = MockCustomerRepository::default();
    let move_calls = customer_repo.move_seat_calls.clone();
    let service = build_member_plan_service(
        team_repo,
        customer_repo,
        MockUserRolesAndPermissionsService::default(),
    );

    let member = service
        .set_team_member_plan(
            test_team_receipt::<AdminTeamRole>(team_id, &admin_id),
            &MacroUserIdStr::parse_from_str(member_id).unwrap(),
            SeatPlan::Max,
        )
        .await
        .unwrap();

    assert_eq!(member.plan, SeatPlan::Max);
    assert!(move_calls.lock().unwrap().is_empty());
    assert!(plan_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn set_team_member_plan_upgrades_premium_seat_to_max_and_swaps_tier_role() {
    let team_id = uuid::Uuid::from_u128(5105);
    let admin_id = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let member_id = "macro|member@example.com";
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls)
        .with_team_members(vec![make_team_member(team_id, member_id, TeamRole::Member)]);
    team_repo.team_subscription_id = Some("sub_team".parse().unwrap());
    let plan_calls = team_repo.patch_team_member_plan_calls.clone();
    let customer_repo = MockCustomerRepository::default();
    let move_calls = customer_repo.move_seat_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let upsert_calls = roles_service.upsert_calls.clone();
    let remove_calls = roles_service.remove_calls.clone();
    let billing = RecordingOpenSeatRelease::default();
    let service = build_member_plan_service(team_repo, customer_repo, roles_service)
        .with_open_seat_release(billing.clone());

    let member = service
        .set_team_member_plan(
            test_team_receipt::<AdminTeamRole>(team_id, &admin_id),
            &MacroUserIdStr::parse_from_str(member_id).unwrap(),
            SeatPlan::Max,
        )
        .await
        .unwrap();

    assert_eq!(
        billing.plan_changes.lock().unwrap().as_slice(),
        &[(
            member_id.to_string(),
            Some(SeatPlan::Premium),
            SeatPlan::Max
        )]
    );
    assert_eq!(member.plan, SeatPlan::Max);
    assert_eq!(
        *move_calls.lock().unwrap(),
        vec![("sub_team".to_string(), SeatPlan::Premium, SeatPlan::Max)]
    );
    assert_eq!(
        *plan_calls.lock().unwrap(),
        vec![(team_id, member_id.to_string(), SeatPlan::Max)]
    );
    assert_eq!(
        *upsert_calls.lock().unwrap(),
        vec![(
            member_id.to_string(),
            vec![RoleId::TeamSubscriber, RoleId::SubMax]
        )]
    );
    assert_eq!(
        *remove_calls.lock().unwrap(),
        vec![(
            member_id.to_string(),
            vec![
                RoleId::SubHaiku,
                RoleId::SubSonnet,
                RoleId::SubOpus,
                RoleId::SubBusiness
            ]
        )]
    );
}

#[tokio::test]
async fn set_team_member_plan_rejects_free_teams() {
    let team_id = uuid::Uuid::from_u128(5102);
    let admin_id = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let member_id = "macro|member@example.com";
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let member = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, member_id, TeamRole::Member)
    };
    let team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls)
        .with_team_members(vec![member]);
    let plan_calls = team_repo.patch_team_member_plan_calls.clone();
    let customer_repo = MockCustomerRepository::default();
    let move_calls = customer_repo.move_seat_calls.clone();
    let service = build_member_plan_service(
        team_repo,
        customer_repo,
        MockUserRolesAndPermissionsService::default(),
    );

    let error = service
        .set_team_member_plan(
            test_team_receipt::<AdminTeamRole>(team_id, &admin_id),
            &MacroUserIdStr::parse_from_str(member_id).unwrap(),
            SeatPlan::Premium,
        )
        .await
        .unwrap_err();

    assert!(matches!(error, SetTeamMemberPlanError::TeamNotPaying));
    assert!(move_calls.lock().unwrap().is_empty());
    assert!(plan_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn set_team_member_plan_enterprise_downgrade_skips_stripe_but_records_plan_and_roles() {
    let team_id = uuid::Uuid::from_u128(5103);
    let admin_id = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let member_id = "macro|member@example.com";
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let member = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, member_id, TeamRole::Member)
    };
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls)
        .with_team_members(vec![member]);
    team_repo.enterprise = true;
    let plan_calls = team_repo.patch_team_member_plan_calls.clone();
    let customer_repo = MockCustomerRepository::default();
    let move_calls = customer_repo.move_seat_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let upsert_calls = roles_service.upsert_calls.clone();
    let service = build_member_plan_service(team_repo, customer_repo, roles_service);

    service
        .set_team_member_plan(
            test_team_receipt::<AdminTeamRole>(team_id, &admin_id),
            &MacroUserIdStr::parse_from_str(member_id).unwrap(),
            SeatPlan::Premium,
        )
        .await
        .unwrap();

    assert!(move_calls.lock().unwrap().is_empty());
    assert_eq!(
        *plan_calls.lock().unwrap(),
        vec![(team_id, member_id.to_string(), SeatPlan::Premium)]
    );
    assert_eq!(upsert_calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn set_team_member_plan_rolls_back_seat_move_when_recording_plan_fails() {
    let team_id = uuid::Uuid::from_u128(5104);
    let admin_id = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let member_id = "macro|member@example.com";
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let member = TeamMember {
        plan: SeatPlan::Premium,
        ..make_team_member(team_id, member_id, TeamRole::Member)
    };
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls)
        .with_team_members(vec![member]);
    team_repo.team_subscription_id = Some("sub_team".parse().unwrap());
    team_repo.fail_patch_team_member_plan = true;
    let customer_repo = MockCustomerRepository::default();
    let move_calls = customer_repo.move_seat_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let upsert_calls = roles_service.upsert_calls.clone();
    let service = build_member_plan_service(team_repo, customer_repo, roles_service);

    let error = service
        .set_team_member_plan(
            test_team_receipt::<AdminTeamRole>(team_id, &admin_id),
            &MacroUserIdStr::parse_from_str(member_id).unwrap(),
            SeatPlan::Max,
        )
        .await
        .unwrap_err();

    assert!(matches!(error, SetTeamMemberPlanError::TeamError(_)));
    assert_eq!(
        *move_calls.lock().unwrap(),
        vec![
            ("sub_team".to_string(), SeatPlan::Premium, SeatPlan::Max),
            ("sub_team".to_string(), SeatPlan::Max, SeatPlan::Premium),
        ]
    );
    assert!(upsert_calls.lock().unwrap().is_empty());
}

#[test]
fn seat_plan_maps_to_tier_roles() {
    assert_eq!(SeatPlan::Premium.role(), RoleId::SubOpus);
    assert_eq!(SeatPlan::Max.role(), RoleId::SubMax);
    assert!(!SeatPlan::Max.other_tier_roles().contains(&RoleId::SubMax));
    assert!(SeatPlan::Max.other_tier_roles().contains(&RoleId::SubOpus));
    assert_eq!(
        SeatPlan::from_roles(&HashSet::from([RoleId::SubOpus])),
        SeatPlan::Premium
    );
    assert_eq!(
        SeatPlan::from_roles(&HashSet::from([
            RoleId::SubOpus,
            RoleId::SubBusiness,
            RoleId::SubMax
        ])),
        SeatPlan::Max
    );
    assert_eq!(SeatPlan::from_roles(&HashSet::new()), SeatPlan::Premium);
}

#[tokio::test]
async fn team_payment_patch_payment_status_delegates_to_repository() {
    let team_id = uuid::Uuid::from_u128(5002);
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    let payment_update_calls = team_repo.payment_update_calls.clone();
    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    service
        .patch_team_payment_status(&team_id, false)
        .await
        .unwrap();
    service
        .patch_team_payment_status(&team_id, true)
        .await
        .unwrap();

    assert_eq!(
        *payment_update_calls.lock().unwrap(),
        vec![(team_id, false), (team_id, true)]
    );
}

#[tokio::test]
async fn create_team_sets_slug_from_name_or_uses_default() {
    let owner = MacroUserIdStr::parse_from_str("macro|creator@gmail.com").unwrap();

    for (team_name, expected_slug) in [
        ("Product Engineering", "PRODUCT_ENGINEERING"),
        ("Team 42", "MACRO"),
    ] {
        let team_repository =
            MockTeamRepository::new(Vec::new(), team_name, Arc::new(Mutex::new(Vec::new())));
        let create_team_calls = team_repository.create_team_calls.clone();
        let service = TeamServiceImpl::new(
            team_repository,
            MockCustomerRepository::default(),
            RecordingChannelService::default(),
            MockUserRolesAndPermissionsService::default(),
            Arc::new(MockNotificationIngress::new(HashSet::new())),
            NoOpCrmEnqueuer,
            NoOpTeamCrmSettingsRepository,
        );

        service
            .create_team(&owner, team_name, None, true)
            .await
            .unwrap();

        assert_eq!(
            *create_team_calls.lock().unwrap(),
            vec![(team_name.to_string(), expected_slug.to_string())]
        );
    }
}

#[tokio::test]
async fn create_team_creates_default_team_channel() {
    let owner = MacroUserIdStr::parse_from_str("macro|creator@example.com").unwrap();
    let team_id = uuid::Uuid::from_u128(2000);
    let team = Team::new(
        team_id,
        "Persisted Team Name".to_string(),
        "PERSISTED_TEAM_NAME".to_string(),
        owner.clone().into_owned(),
        false,
        false,
    );
    let mut team_repository = MockTeamRepository::new(
        Vec::new(),
        "Requested Team Name",
        Arc::new(Mutex::new(Vec::new())),
    );
    team_repository.created_team = team;
    let channel_service = RecordingChannelService::default();
    let create_calls = channel_service.create_calls.clone();
    let ensure_dms_calls = channel_service.ensure_dms_calls.clone();
    let service = TeamServiceImpl::new(
        team_repository,
        MockCustomerRepository::default(),
        channel_service,
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    service
        .create_team(&owner, "Requested Team Name", None, true)
        .await
        .unwrap();

    let create_calls = create_calls.lock().unwrap();
    assert_eq!(create_calls.len(), 1);
    let call = &create_calls[0];
    assert_eq!(
        call.actor,
        Sender::new_from_user(owner.clone().into_owned())
    );
    assert_eq!(call.actor_org_id, None);
    assert_eq!(call.request.name.as_deref(), Some("Persisted Team Name"));
    assert_eq!(call.request.channel_type, ChannelType::Team);
    assert_eq!(call.request.team_id, Some(team_id));
    assert!(call.request.auto_join_team);
    assert_eq!(
        call.request.participants,
        HashSet::from([owner.into_owned()])
    );
    assert!(ensure_dms_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn create_team_fails_when_default_team_channel_creation_fails() {
    let owner = MacroUserIdStr::parse_from_str("macro|creator@example.com").unwrap();
    let team = Team::new(
        uuid::Uuid::from_u128(2001),
        "Failed Channel Team".to_string(),
        "FAILED_CHANNEL_TEAM".to_string(),
        owner.clone().into_owned(),
        false,
        false,
    );
    let mut team_repository = MockTeamRepository::new(
        Vec::new(),
        "Failed Channel Team",
        Arc::new(Mutex::new(Vec::new())),
    );
    team_repository.created_team = team;
    let analytics_events = Arc::new(Mutex::new(Vec::new()));
    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new_with_analytics(
        team_repository,
        MockCustomerRepository::default(),
        RecordingChannelService {
            fail_create: true,
            ..Default::default()
        },
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(analytics_events.clone()),
    )
    .with_event_broker(event_broker.clone());

    let result = service
        .create_team(&owner, "Failed Channel Team", None, true)
        .await;

    assert!(matches!(result, Err(CreateTeamError::StorageLayerError(_))));
    assert!(analytics_events.lock().unwrap().is_empty());
    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn test_create_team_moves_github_installation_to_created_team() {
    let user_id = MacroUserIdStr::parse_from_str("macro|creator@example.com").unwrap();
    let team = Team::new(
        uuid::Uuid::from_u128(2000),
        "New Team".to_string(),
        "NEW_TEAM".to_string(),
        user_id.clone().into_owned(),
        false,
        false,
    );
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.created_team = team.clone();
    let move_calls = team_repo.github_installation_move_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let created_team = service
        .create_team(
            &user_id,
            "New Team",
            Some(&"sub_test".parse().unwrap()),
            true,
        )
        .await
        .unwrap();

    assert_eq!(created_team.id(), team.id());
    assert_eq!(
        *move_calls.lock().unwrap(),
        vec![(user_id.as_ref().to_string(), *team.id())]
    );
}

#[tokio::test]
async fn test_create_team_propagates_github_installation_move_failure() {
    let user_id = MacroUserIdStr::parse_from_str("macro|creator@example.com").unwrap();
    let team = Team::new(
        uuid::Uuid::from_u128(2001),
        "New Team".to_string(),
        "NEW_TEAM".to_string(),
        user_id.clone().into_owned(),
        false,
        false,
    );
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.created_team = team.clone();
    team_repo.fail_github_installation_move = true;
    let move_calls = team_repo.github_installation_move_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let err = service
        .create_team(
            &user_id,
            "New Team",
            Some(&"sub_test".parse().unwrap()),
            true,
        )
        .await
        .err()
        .unwrap();

    assert!(matches!(err, CreateTeamError::StorageLayerError(_)));
    assert_eq!(
        *move_calls.lock().unwrap(),
        vec![(user_id.as_ref().to_string(), *team.id())]
    );
}

#[tokio::test]
async fn team_analytics_create_team_emits_created_event_with_team_id() {
    let user_id = MacroUserIdStr::parse_from_str("macro|creator@example.com").unwrap();
    let team_id = uuid::Uuid::from_u128(2100);
    let team = Team::new(
        team_id,
        "Analytics Team".to_string(),
        "ANALYTICS_TEAM".to_string(),
        user_id.clone().into_owned(),
        false,
        false,
    );
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.created_team = team;

    let events = Arc::new(Mutex::new(Vec::new()));
    let service = build_service_with_analytics(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        MockTeamAnalytics::new(events.clone()),
    );

    service
        .create_team(
            &user_id,
            "Analytics Team",
            Some(&"sub_test".parse().unwrap()),
            true,
        )
        .await
        .unwrap();

    let events = events.lock().unwrap();
    assert_eq!(events.len(), 1);
    match &events[0] {
        TeamAnalyticsEvent::TeamCreated {
            team_id: event_team_id,
            owner_id,
            team_name,
        } => {
            assert_eq!(*event_team_id, team_id);
            assert_eq!(owner_id.as_ref(), user_id.as_ref());
            assert_eq!(team_name, "Analytics Team");
        }
        event => panic!("unexpected event: {event:?}"),
    }
}

#[tokio::test]
async fn team_analytics_failure_is_swallowed_by_create_team() {
    let user_id = MacroUserIdStr::parse_from_str("macro|creator@example.com").unwrap();
    let team_id = uuid::Uuid::from_u128(2101);
    let team = Team::new(
        team_id,
        "Analytics Team".to_string(),
        "ANALYTICS_TEAM".to_string(),
        user_id.clone().into_owned(),
        false,
        false,
    );
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.created_team = team;

    let events = Arc::new(Mutex::new(Vec::new()));
    let service = build_service_with_analytics(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        MockTeamAnalytics::failing(events.clone()),
    );

    let result = service
        .create_team(
            &user_id,
            "Analytics Team",
            Some(&"sub_test".parse().unwrap()),
            true,
        )
        .await;

    assert!(result.is_ok());
    assert_eq!(events.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn team_analytics_create_team_does_not_emit_when_side_effect_fails() {
    let user_id = MacroUserIdStr::parse_from_str("macro|creator@example.com").unwrap();
    let team = Team::new(
        uuid::Uuid::from_u128(2102),
        "Analytics Team".to_string(),
        "ANALYTICS_TEAM".to_string(),
        user_id.clone().into_owned(),
        false,
        false,
    );
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.created_team = team;
    team_repo.fail_github_installation_move = true;

    let events = Arc::new(Mutex::new(Vec::new()));
    let service = build_service_with_analytics(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        MockTeamAnalytics::new(events.clone()),
    );

    let err = service
        .create_team(
            &user_id,
            "Analytics Team",
            Some(&"sub_test".parse().unwrap()),
            true,
        )
        .await
        .err()
        .unwrap();

    assert!(matches!(err, CreateTeamError::StorageLayerError(_)));
    assert!(events.lock().unwrap().is_empty());
}

fn build_service_for_premium_check(
    stripe_customer_id: Option<stripe::CustomerId>,
    no_active_subscription: bool,
) -> impl TeamService {
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.stripe_customer_id = stripe_customer_id;
    TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository {
            no_active_subscription,
            ..Default::default()
        },
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
}

#[tokio::test]
async fn test_is_user_premium_with_active_subscription() {
    let user_id = MacroUserIdStr::parse_from_str("macro|premium@example.com").unwrap();
    let service = build_service_for_premium_check(Some("cus_test".parse().unwrap()), false);

    assert!(service.is_user_premium(&user_id).await.unwrap().is_some());
}

#[tokio::test]
async fn test_is_user_premium_without_stripe_customer() {
    let user_id = MacroUserIdStr::parse_from_str("macro|free@example.com").unwrap();
    let service = build_service_for_premium_check(None, false);

    assert!(service.is_user_premium(&user_id).await.unwrap().is_none());
}

#[tokio::test]
async fn test_is_user_premium_without_active_subscription() {
    let user_id = MacroUserIdStr::parse_from_str("macro|lapsed@example.com").unwrap();
    let service = build_service_for_premium_check(Some("cus_test".parse().unwrap()), true);

    assert!(service.is_user_premium(&user_id).await.unwrap().is_none());
}

#[tokio::test]
async fn test_is_user_premium_surfaces_a_stripe_failure() {
    let user_id = MacroUserIdStr::parse_from_str("macro|premium@example.com").unwrap();
    let mut team_repo =
        MockTeamRepository::new(Vec::new(), "Test Team", Arc::new(Mutex::new(Vec::new())));
    team_repo.stripe_customer_id = Some("cus_test".parse().unwrap());
    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository {
            fail_subscription_lookup: true,
            ..Default::default()
        },
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let err = service.is_user_premium(&user_id).await.err().unwrap();

    assert!(matches!(err, TeamError::StorageLayerError(_)));
}

#[tokio::test]
async fn invite_users_to_team_enterprise_bypasses_billing_and_preserves_side_effects() {
    let team_id = uuid::Uuid::from_u128(6000);
    let invite_id = uuid::Uuid::from_u128(6001);
    let invited_by = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(
        vec![make_invite("member@example.com", invite_id, team_id)],
        "Enterprise Team",
        mark_sent_calls.clone(),
    )
    .with_enterprise(true);
    team_repo.team_payment_status = false;
    team_repo.team_subscription_id = Some("sub_enterprise_sentinel".parse().unwrap());
    team_repo.stripe_customer_id = Some("cus_enterprise_sentinel".parse().unwrap());
    team_repo.team_plan = Some(TeamPlan::Idea);
    team_repo.seat_count = FORMER_IDEA_MEMBER_LIMIT - 1;

    let enterprise_status_lookup_calls = team_repo.enterprise_status_lookup_calls.clone();
    let payment_status_lookup_calls = team_repo.team_payment_status_lookup_calls.clone();
    let subscription_id_lookup_calls = team_repo.team_subscription_id_lookup_calls.clone();
    let stripe_customer_id_lookup_calls = team_repo.stripe_customer_id_lookup_calls.clone();
    let get_team_by_id_calls = team_repo.get_team_by_id_calls.clone();
    let invitation_persistence_calls = team_repo.invite_users_to_team_calls.clone();
    let subscription_update_calls = team_repo.subscription_update_calls.clone();
    let payment_update_calls = team_repo.payment_update_calls.clone();

    let customer_repo = MockCustomerRepository::default();
    let customer_subscription_lookup_calls = customer_repo.subscription_lookup_calls.clone();
    let convert_calls = customer_repo.convert_calls.clone();
    let increment_calls = customer_repo.increment_calls.clone();
    let decrement_calls = customer_repo.decrement_calls.clone();
    let notification_ingress = Arc::new(MockNotificationIngress::new(HashSet::new()));
    let analytics_events = Arc::new(Mutex::new(Vec::new()));
    let service = TeamServiceImpl::new_with_analytics(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        notification_ingress.clone(),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(analytics_events.clone()),
    );

    let invite_emails = vec![
        Email::parse_from_str("member@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invite_emails.as_slice()).unwrap();
    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);

    let result = service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap();

    assert_eq!(result.len(), 1);
    assert_eq!(result[0].team_invite_id, invite_id);
    assert_eq!(*enterprise_status_lookup_calls.lock().unwrap(), 1);
    assert_eq!(*payment_status_lookup_calls.lock().unwrap(), 0);
    assert_eq!(*subscription_id_lookup_calls.lock().unwrap(), 0);
    assert_eq!(*stripe_customer_id_lookup_calls.lock().unwrap(), 0);
    assert_eq!(*get_team_by_id_calls.lock().unwrap(), 0);
    assert_eq!(*customer_subscription_lookup_calls.lock().unwrap(), 0);
    assert!(convert_calls.lock().unwrap().is_empty());
    assert!(subscription_update_calls.lock().unwrap().is_empty());
    assert!(payment_update_calls.lock().unwrap().is_empty());
    assert!(increment_calls.lock().unwrap().is_empty());
    assert!(decrement_calls.lock().unwrap().is_empty());

    assert_eq!(*invitation_persistence_calls.lock().unwrap(), 1);
    assert_eq!(notification_ingress.call_count.load(Ordering::SeqCst), 1);
    assert_eq!(*mark_sent_calls.lock().unwrap(), vec![vec![invite_id]]);
    assert_eq!(invitee_plans_sent(&notification_ingress), ["premium"]);

    let events = analytics_events.lock().unwrap();
    assert_eq!(events.len(), 1);
    match &events[0] {
        TeamAnalyticsEvent::TeamInvited {
            team_id: event_team_id,
            team_invite_id,
            inviter_id,
            team_name,
        } => {
            assert_eq!(*event_team_id, team_id);
            assert_eq!(*team_invite_id, invite_id);
            assert_eq!(inviter_id.as_ref(), invited_by.as_ref());
            assert_eq!(team_name.as_deref(), Some("Enterprise Team"));
        }
        event => panic!("unexpected event: {event:?}"),
    }
}

/// The inviter name each sent invite email carried, in send order.
fn inviter_names_sent(notification_ingress: &MockNotificationIngress) -> Vec<serde_json::Value> {
    notification_ingress
        .recorded_requests
        .lock()
        .unwrap()
        .iter()
        .map(|request| request["req"]["notification"]["content"]["inviterName"].clone())
        .collect()
}

/// Invites one member and returns the inviter names the invite emails carried.
async fn inviter_names_for_invite(team_repo: MockTeamRepository) -> Vec<serde_json::Value> {
    let team_id = uuid::Uuid::from_u128(7200);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let notification_ingress = Arc::new(MockNotificationIngress::new(HashSet::new()));
    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        notification_ingress.clone(),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let invites = vec![
        Email::parse_from_str("member@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invites.as_slice()).unwrap();
    service
        .invite_users_to_team(
            test_team_receipt::<MemberTeamRole>(team_id, &owner_id),
            invites,
            false,
        )
        .await
        .unwrap();

    inviter_names_sent(&notification_ingress)
}

fn invite_name_team_repo() -> MockTeamRepository {
    let team_id = uuid::Uuid::from_u128(7200);
    MockTeamRepository::new(
        vec![make_invite(
            "member@example.com",
            uuid::Uuid::from_u128(7201),
            team_id,
        )],
        "Acme",
        Arc::new(Mutex::new(Vec::new())),
    )
}

#[tokio::test]
async fn invite_email_names_the_inviter() {
    let names = inviter_names_for_invite(invite_name_team_repo()).await;
    assert_eq!(names, ["Olivia Owner"]);
}

/// The email falls back to the inviter's address, so neither a missing name
/// nor a failed lookup stops the invite.
#[tokio::test]
async fn invite_email_is_sent_without_the_inviters_name() {
    let mut unnamed = invite_name_team_repo();
    unnamed.user_display_name = None;
    let mut failed = invite_name_team_repo();
    failed.fail_user_display_name = true;

    for team_repo in [unnamed, failed] {
        let names = inviter_names_for_invite(team_repo).await;
        assert_eq!(names, [serde_json::Value::Null]);
    }
}

/// The plan each sent invite email promised, in send order.
fn invitee_plans_sent(notification_ingress: &MockNotificationIngress) -> Vec<serde_json::Value> {
    notification_ingress
        .recorded_requests
        .lock()
        .unwrap()
        .iter()
        .map(|request| request["req"]["notification"]["content"]["inviteePlan"].clone())
        .collect()
}

/// Invites one member to a team in the given billing state and returns the
/// plans the invite emails promised.
async fn invitee_plans_for_team(
    in_good_standing: bool,
    team_subscription_id: Option<&str>,
    customer_repo: MockCustomerRepository,
) -> Vec<serde_json::Value> {
    let team_id = uuid::Uuid::from_u128(7100);
    let invite_id = uuid::Uuid::from_u128(7101);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mut team_repo = MockTeamRepository::new(
        vec![make_invite("member@example.com", invite_id, team_id)],
        "Acme",
        Arc::new(Mutex::new(Vec::new())),
    )
    .with_team(Team::new(
        team_id,
        "Acme".to_string(),
        "acme".to_string(),
        owner_id.clone().into_owned(),
        false,
        false,
    ));
    team_repo.team_payment_status = in_good_standing;
    team_repo.team_subscription_id = team_subscription_id.map(|id| id.parse().unwrap());
    team_repo.stripe_customer_id = Some("cus_invitee_plan".parse().unwrap());

    let notification_ingress = Arc::new(MockNotificationIngress::new(HashSet::new()));
    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        notification_ingress.clone(),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let invites = vec![
        Email::parse_from_str("member@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invites.as_slice()).unwrap();
    service
        .invite_users_to_team(
            test_team_receipt::<MemberTeamRole>(team_id, &owner_id),
            invites,
            false,
        )
        .await
        .unwrap();

    invitee_plans_sent(&notification_ingress)
}

#[tokio::test]
async fn invite_email_offers_pro_from_a_team_with_a_subscription() {
    let plans = invitee_plans_for_team(true, Some("sub_paying"), Default::default()).await;
    assert_eq!(plans, ["premium"]);
}

#[tokio::test]
async fn invite_email_offers_no_pro_from_a_team_without_a_subscription() {
    // In good standing but unbilled: `join_team` grants a free membership.
    let plans = invitee_plans_for_team(true, None, Default::default()).await;
    assert_eq!(plans, ["free"]);
}

#[tokio::test]
async fn invite_email_offers_pro_once_the_owners_subscription_is_linked() {
    let plans = invitee_plans_for_team(false, None, Default::default()).await;
    assert_eq!(plans, ["premium"]);
}

#[tokio::test]
async fn invite_email_offers_no_pro_when_the_owner_has_no_active_subscription() {
    let customer_repo = MockCustomerRepository {
        no_active_subscription: true,
        ..Default::default()
    };
    let plans = invitee_plans_for_team(false, None, customer_repo).await;
    assert_eq!(plans, ["free"]);
}

#[tokio::test]
async fn invite_users_to_team_blocked_for_member_when_non_admin_invites_disabled() {
    let team_id = uuid::Uuid::from_u128(6100);
    let invite_id = uuid::Uuid::from_u128(6101);
    let invited_by = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(
        vec![make_invite("new@example.com", invite_id, team_id)],
        "Locked Down Team",
        mark_sent_calls.clone(),
    )
    .with_enterprise(true)
    .with_allow_non_admin_invites(false)
    .with_caller_team_role(Some(TeamRole::Member));

    let invitation_persistence_calls = team_repo.invite_users_to_team_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let invite_emails = vec![
        Email::parse_from_str("new@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invite_emails.as_slice()).unwrap();
    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);

    let error = service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        InviteUsersToTeamError::NonAdminInvitesDisabled
    ));
    assert_eq!(*invitation_persistence_calls.lock().unwrap(), 0);
    assert!(mark_sent_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn invite_users_to_team_caps_new_invites_per_day() {
    let team_id = uuid::Uuid::from_u128(6140);
    let invite_id = uuid::Uuid::from_u128(6141);
    let invited_by = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(
        vec![make_invite("new@example.com", invite_id, team_id)],
        "Busy Team",
        mark_sent_calls.clone(),
    );
    let recent = |n: u128, created_at| TeamInviteDetails {
        id: uuid::Uuid::from_u128(7000 + n),
        email: format!("invitee{n}@example.com"),
        team_id,
        team_role: TeamRole::Member,
        invited_by: "macro|owner@example.com".to_string(),
        created_at,
        last_sent_at: created_at,
        is_agent: false,
    };
    let now = chrono::Utc::now();
    // A day-old invite no longer counts toward today's limit.
    team_repo.pending_team_invites = (0..MAX_TEAM_INVITES_PER_DAY as u128)
        .map(|n| recent(n, now))
        .chain([recent(999, now - chrono::Duration::days(2))])
        .collect();
    let invitation_persistence_calls = team_repo.invite_users_to_team_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let invite_emails = vec![
        Email::parse_from_str("new@example.com")
            .unwrap()
            .lowercase(),
    ];
    let error = service
        .invite_users_to_team(
            test_team_receipt::<MemberTeamRole>(team_id, &invited_by),
            non_empty::NonEmpty::new(invite_emails.as_slice()).unwrap(),
            false,
        )
        .await
        .unwrap_err();

    assert!(matches!(error, InviteUsersToTeamError::TooManyEmails));
    assert_eq!(*invitation_persistence_calls.lock().unwrap(), 0);
    assert!(mark_sent_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn invite_users_to_team_allowed_for_admin_when_non_admin_invites_disabled() {
    let team_id = uuid::Uuid::from_u128(6110);
    let invite_id = uuid::Uuid::from_u128(6111);
    let invited_by = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(
        vec![make_invite("new@example.com", invite_id, team_id)],
        "Locked Down Team",
        mark_sent_calls.clone(),
    )
    .with_enterprise(true)
    .with_allow_non_admin_invites(false)
    .with_caller_team_role(Some(TeamRole::Admin));

    let invitation_persistence_calls = team_repo.invite_users_to_team_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let invite_emails = vec![
        Email::parse_from_str("new@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invite_emails.as_slice()).unwrap();
    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);

    let result = service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap();

    assert_eq!(result.len(), 1);
    assert_eq!(result[0].team_invite_id, invite_id);
    assert_eq!(*invitation_persistence_calls.lock().unwrap(), 1);
}

#[tokio::test]
async fn toggle_allow_non_admin_invites_delegates_to_repository() {
    let team_id = uuid::Uuid::from_u128(6120);
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(vec![], "Team", mark_sent_calls);
    let toggle_calls = team_repo.non_admin_invites_toggle_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let receipt = test_team_receipt::<AdminTeamRole>(team_id, &owner);

    // Mock defaults to allow=true, so a toggle returns false.
    let allow = service
        .toggle_allow_non_admin_invites(receipt)
        .await
        .unwrap();

    assert!(!allow);
    assert_eq!(*toggle_calls.lock().unwrap(), vec![team_id]);
}

#[tokio::test]
async fn invite_users_to_team_enterprise_allows_invites_past_former_plan_limit() {
    let team_id = uuid::Uuid::from_u128(6010);
    let invite_id = uuid::Uuid::from_u128(6011);
    let invited_by = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(
        vec![make_invite("member@example.com", invite_id, team_id)],
        "Enterprise Team",
        mark_sent_calls.clone(),
    )
    .with_enterprise(true);
    team_repo.team_payment_status = false;
    team_repo.team_subscription_id = Some("sub_enterprise_sentinel".parse().unwrap());
    team_repo.team_plan = Some(TeamPlan::Idea);
    team_repo.seat_count = FORMER_IDEA_MEMBER_LIMIT;

    let payment_status_lookup_calls = team_repo.team_payment_status_lookup_calls.clone();
    let subscription_id_lookup_calls = team_repo.team_subscription_id_lookup_calls.clone();
    let invitation_persistence_calls = team_repo.invite_users_to_team_calls.clone();
    let notification_ingress = Arc::new(MockNotificationIngress::new(HashSet::new()));
    let analytics_events = Arc::new(Mutex::new(Vec::new()));
    let service = TeamServiceImpl::new_with_analytics(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        notification_ingress.clone(),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(analytics_events.clone()),
    );

    let invite_emails = vec![
        Email::parse_from_str("member@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invite_emails.as_slice()).unwrap();
    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);

    let result = service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap();

    assert_eq!(result.len(), 1);
    assert_eq!(result[0].team_invite_id, invite_id);
    assert_eq!(*payment_status_lookup_calls.lock().unwrap(), 0);
    assert_eq!(*subscription_id_lookup_calls.lock().unwrap(), 0);
    assert_eq!(*invitation_persistence_calls.lock().unwrap(), 1);
    assert_eq!(notification_ingress.call_count.load(Ordering::SeqCst), 1);
    assert_eq!(*mark_sent_calls.lock().unwrap(), vec![vec![invite_id]]);
    assert_eq!(analytics_events.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn invite_users_to_team_enterprise_status_lookup_failure_precedes_persistence() {
    let team_id = uuid::Uuid::from_u128(6020);
    let invite_id = uuid::Uuid::from_u128(6021);
    let invited_by = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(
        vec![make_invite("member@example.com", invite_id, team_id)],
        "Enterprise Team",
        mark_sent_calls,
    );
    team_repo.fail_enterprise_status_lookup = true;

    let enterprise_status_lookup_calls = team_repo.enterprise_status_lookup_calls.clone();
    let payment_status_lookup_calls = team_repo.team_payment_status_lookup_calls.clone();
    let invitation_persistence_calls = team_repo.invite_users_to_team_calls.clone();
    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let invite_emails = vec![
        Email::parse_from_str("member@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invite_emails.as_slice()).unwrap();
    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);

    let error = service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        InviteUsersToTeamError::TeamError(TeamError::StorageLayerError(_))
    ));
    assert_eq!(*enterprise_status_lookup_calls.lock().unwrap(), 1);
    assert_eq!(*payment_status_lookup_calls.lock().unwrap(), 0);
    assert_eq!(*invitation_persistence_calls.lock().unwrap(), 0);
}

/// When one notification fails, only the successful invite IDs are passed to
/// mark_invites_sent.
#[tokio::test]
async fn test_invite_marks_sent_only_for_successful_notifications() {
    let team_id = uuid::Uuid::from_u128(1);
    let invite_id_1 = uuid::Uuid::from_u128(101);
    let invite_id_2 = uuid::Uuid::from_u128(102);
    let invite_id_3 = uuid::Uuid::from_u128(103);

    let invites = vec![
        make_invite("alice@example.com", invite_id_1, team_id),
        make_invite("bob@example.com", invite_id_2, team_id),
        make_invite("carol@example.com", invite_id_3, team_id),
    ];

    // The second notification (bob, index 1) will fail
    let fail_indices = HashSet::from([1]);
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let (service, _notification_ingress) =
        build_service(invites, fail_indices, mark_sent_calls.clone());

    let invited_by = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let invites = vec![
        Email::parse_from_str("alice@example.com")
            .unwrap()
            .lowercase(),
        Email::parse_from_str("bob@example.com")
            .unwrap()
            .lowercase(),
        Email::parse_from_str("carol@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invites.as_slice()).unwrap();

    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);
    let result = service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap();

    // All three invites should be returned regardless of notification success
    assert_eq!(result.len(), 3);

    // mark_invites_sent should be called once with only alice and carol's IDs
    let marks = mark_sent_calls.lock().unwrap();
    assert_eq!(marks.len(), 1);
    let marked_ids = &marks[0];
    assert_eq!(marked_ids.len(), 2);
    assert!(marked_ids.contains(&invite_id_1)); // alice succeeded
    assert!(!marked_ids.contains(&invite_id_2)); // bob failed
    assert!(marked_ids.contains(&invite_id_3)); // carol succeeded
}

/// When all notifications fail, mark_invites_sent is never called.
#[tokio::test]
async fn test_invite_does_not_call_mark_sent_when_all_notifications_fail() {
    let team_id = uuid::Uuid::from_u128(1);
    let invite_id = uuid::Uuid::from_u128(201);

    let invites = vec![make_invite("fail@example.com", invite_id, team_id)];

    // The only notification (index 0) fails
    let fail_indices = HashSet::from([0]);
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let (service, _notification_ingress) =
        build_service(invites, fail_indices, mark_sent_calls.clone());

    let invited_by = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let invites = vec![
        Email::parse_from_str("fail@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invites.as_slice()).unwrap();

    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);
    service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap();

    // mark_invites_sent should NOT be called since all notifications failed
    assert!(mark_sent_calls.lock().unwrap().is_empty());
}

/// When all notifications succeed, all invite IDs are passed to mark_invites_sent.
#[tokio::test]
async fn test_invite_marks_all_sent_when_all_notifications_succeed() {
    let team_id = uuid::Uuid::from_u128(1);
    let invite_id_1 = uuid::Uuid::from_u128(301);
    let invite_id_2 = uuid::Uuid::from_u128(302);

    let invites = vec![
        make_invite("one@example.com", invite_id_1, team_id),
        make_invite("two@example.com", invite_id_2, team_id),
    ];

    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let (service, _notification_ingress) = build_service(
        invites,
        HashSet::new(), // all succeed
        mark_sent_calls.clone(),
    );

    let invited_by = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let invites = vec![
        Email::parse_from_str("one@example.com")
            .unwrap()
            .lowercase(),
        Email::parse_from_str("two@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invites.as_slice()).unwrap();

    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);
    service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap();

    let marks = mark_sent_calls.lock().unwrap();
    assert_eq!(marks.len(), 1);
    let marked_ids = &marks[0];
    assert_eq!(marked_ids.len(), 2);
    assert!(marked_ids.contains(&invite_id_1));
    assert!(marked_ids.contains(&invite_id_2));
}

#[tokio::test]
async fn team_analytics_invite_users_emits_invited_events_with_team_id() {
    let team_id = uuid::Uuid::from_u128(310);
    let invite_id_1 = uuid::Uuid::from_u128(311);
    let invite_id_2 = uuid::Uuid::from_u128(312);
    let invites_to_return = vec![
        make_invite("one@example.com", invite_id_1, team_id),
        make_invite("two@example.com", invite_id_2, team_id),
    ];
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(invites_to_return, "Test Team", mark_sent_calls);
    let events = Arc::new(Mutex::new(Vec::new()));
    let service = build_service_with_analytics(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        MockTeamAnalytics::new(events.clone()),
    );

    let invited_by = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let invites = vec![
        Email::parse_from_str("one@example.com")
            .unwrap()
            .lowercase(),
        Email::parse_from_str("two@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invites.as_slice()).unwrap();
    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);

    service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap();

    let events = events.lock().unwrap();
    assert_eq!(events.len(), 2);
    for (event, expected_invite_id) in events.iter().zip([invite_id_1, invite_id_2]) {
        match event {
            TeamAnalyticsEvent::TeamInvited {
                team_id: event_team_id,
                team_invite_id,
                inviter_id,
                team_name,
            } => {
                assert_eq!(*event_team_id, team_id);
                assert_eq!(*team_invite_id, expected_invite_id);
                assert_eq!(inviter_id.as_ref(), invited_by.as_ref());
                assert_eq!(team_name.as_deref(), Some("Test Team"));
            }
            event => panic!("unexpected event: {event:?}"),
        }
    }
}

#[tokio::test]
async fn team_analytics_invite_users_does_not_emit_when_invite_creation_fails() {
    let team_id = uuid::Uuid::from_u128(313);
    let invite_id = uuid::Uuid::from_u128(314);
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(
        vec![make_invite("one@example.com", invite_id, team_id)],
        "Test Team",
        mark_sent_calls,
    );
    team_repo.fail_invite_users_to_team = true;
    let events = Arc::new(Mutex::new(Vec::new()));
    let service = build_service_with_analytics(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        MockTeamAnalytics::new(events.clone()),
    );

    let invited_by = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let invites = vec![
        Email::parse_from_str("one@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invites.as_slice()).unwrap();
    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);

    let err = service
        .invite_users_to_team(receipt, invites, false)
        .await
        .err()
        .unwrap();

    assert!(matches!(err, InviteUsersToTeamError::StorageLayerError(_)));
    assert!(events.lock().unwrap().is_empty());
}

/// get_team reports the `crm_enabled` flag stored on the team row.
#[tokio::test]
async fn test_get_team_reports_crm_enabled() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned();
    let team = Team::new(
        team_id,
        "Test Team".to_string(),
        "TEST_TEAM".to_string(),
        owner_id.clone(),
        true,
        false,
    );

    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let team_repo =
        MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls).with_team(team);
    let notification_ingress = Arc::new(MockNotificationIngress::new(HashSet::new()));
    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        notification_ingress,
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &owner_id);
    let team = service.get_team(receipt).await.unwrap();
    assert!(team.team.crm_enabled());
}

#[tokio::test]
async fn get_team_distinguishes_inapplicable_seat_plans_from_lookup_failures() {
    use entity_access::domain::models::{Entity, EntityPermission, TeamRole as AccessTeamRole};

    for (role, paying, enterprise, has_subscription, provider_failure, has_pending) in [
        (AccessTeamRole::Admin, true, false, true, false, true),
        (AccessTeamRole::Owner, true, false, true, false, true),
        (AccessTeamRole::Member, true, false, true, false, true),
        (AccessTeamRole::Admin, false, false, true, false, true),
        (AccessTeamRole::Admin, true, true, true, false, true),
        (AccessTeamRole::Admin, true, false, false, false, true),
        (AccessTeamRole::Admin, true, false, true, true, true),
        (AccessTeamRole::Admin, true, false, true, false, false),
    ] {
        let team_id = uuid::Uuid::from_u128(5501);
        let owner = MacroUserIdStr::try_from("macro|owner@example.com").unwrap();
        let member = make_team_member(team_id, "macro|max@example.com", TeamRole::Member);
        let team = Team::new(
            team_id,
            "Billing".into(),
            "BILLING".into(),
            owner.clone().into_owned(),
            false,
            enterprise,
        );
        let mut repo = MockTeamRepository::new(Vec::new(), "Billing", Default::default())
            .with_team(team)
            .with_team_members(vec![member.clone()]);
        repo.team_subscription_id = has_subscription.then(|| "sub_team".parse().unwrap());
        repo.team_payment_status = paying;
        repo.enterprise = enterprise;
        let pending = crate::domain::model::ScheduledSeatPlan {
            plan: SeatPlan::Premium,
            effective_at: chrono::Utc::now() + chrono::Duration::days(10),
        };
        let customer = MockCustomerRepository {
            pending_plans: if has_pending {
                HashMap::from([
                    (member.user_id.to_string(), pending.clone()),
                    ("macro|foreign@example.com".into(), pending.clone()),
                ])
            } else {
                HashMap::new()
            },
            fail_pending_plans: provider_failure,
            ..Default::default()
        };
        let calls = customer.pending_plans_calls.clone();
        let service = build_member_plan_service(repo, customer, Default::default());
        let receipt = EntityAccessReceipt::<MemberTeamRole>::try_new_authenticated_user(
            owner.into_owned(),
            Entity {
                entity_id: team_id.to_string(),
                entity_type: EntityType::Team,
            },
            EntityPermission::TeamRole { role },
        )
        .unwrap();
        let result = service.get_team(receipt).await.unwrap();
        assert_eq!(*result.team.id(), team_id);
        assert_eq!(result.members.len(), 1);
        let may_query = role != AccessTeamRole::Member && paying && !enterprise && has_subscription;
        assert_eq!(calls.lock().unwrap().len(), usize::from(may_query));
        let expected = (!(may_query && provider_failure)).then(|| {
            if may_query && has_pending {
                HashMap::from([(member.user_id.to_string(), pending)])
            } else {
                HashMap::new()
            }
        });
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(
            json.get("scheduled_seat_plans").is_some(),
            expected.is_some()
        );
        if expected.as_ref().is_some_and(HashMap::is_empty) {
            assert_eq!(json["scheduled_seat_plans"], serde_json::json!({}));
        }
        assert_eq!(result.scheduled_seat_plans, expected);
    }
}

/// CrmEnqueuer that records which users had a populate or depopulate enqueued.
#[derive(Clone, Default)]
struct RecordingCrmEnqueuer {
    populated: Arc<Mutex<Vec<String>>>,
    depopulated: Arc<Mutex<Vec<(uuid::Uuid, String)>>>,
    fail: bool,
}

impl RecordingCrmEnqueuer {
    fn failing() -> Self {
        Self {
            fail: true,
            ..Self::default()
        }
    }
}

impl CrmEnqueuer for RecordingCrmEnqueuer {
    type Err = &'static str;

    async fn enqueue_populate_crm_for_user(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<(), Self::Err> {
        self.populated
            .lock()
            .unwrap()
            .push(macro_id.as_ref().to_string());
        if self.fail {
            Err("CRM enqueue failed")
        } else {
            Ok(())
        }
    }

    async fn enqueue_depopulate_crm_for_user(
        &self,
        team_id: &uuid::Uuid,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<(), Self::Err> {
        self.depopulated
            .lock()
            .unwrap()
            .push((*team_id, macro_id.as_ref().to_string()));
        if self.fail {
            Err("CRM enqueue failed")
        } else {
            Ok(())
        }
    }
}

fn build_crm_enable_service(
    team_id: uuid::Uuid,
    member_ids: &[&str],
) -> (impl TeamService, Arc<Mutex<Vec<String>>>) {
    let members = member_ids
        .iter()
        .map(|id| TeamMember {
            team_id,
            user_id: MacroUserIdStr::parse_from_str(id).unwrap().into_owned(),
            role: TeamRole::Member,
            plan: SeatPlan::Premium,
        })
        .collect();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls)
        .with_team_members(members);
    let enqueuer = RecordingCrmEnqueuer::default();
    let populated = enqueuer.populated.clone();
    let notification_ingress = Arc::new(MockNotificationIngress::new(HashSet::new()));
    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        notification_ingress,
        enqueuer,
        // NoOp reports every enable_crm call as a fresh false → true flip.
        NoOpTeamCrmSettingsRepository,
    );
    (service, populated)
}

/// A legacy team toggle can no longer authorize other members' mailboxes.
#[tokio::test]
async fn legacy_enable_never_enqueues_mailbox_backfill() {
    let team_id = uuid::Uuid::from_u128(7);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let (service, populated) = build_crm_enable_service(
        team_id,
        &["macro|owner@example.com", "macro|member@example.com"],
    );
    for backfill in [true, false] {
        let receipt = test_team_receipt::<AdminTeamRole>(team_id, &owner_id);
        let response = service
            .set_team_crm_enabled(receipt, true, backfill)
            .await
            .unwrap();
        assert!(response.enabled);
        assert!(!response.changed);
        assert_eq!(response.backfill_enqueued, 0);
        assert_eq!(response.backfill_failed, 0);
    }
    assert!(populated.lock().unwrap().is_empty());
}

/// Old clients cannot invoke the destructive team-wide disable/purge flow.
#[tokio::test]
async fn legacy_disable_is_rejected_without_purging_crm() {
    let team_id = uuid::Uuid::from_u128(7);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let (service, populated) = build_crm_enable_service(team_id, &["macro|owner@example.com"]);
    let receipt = test_team_receipt::<AdminTeamRole>(team_id, &owner_id);
    assert!(matches!(
        service.set_team_crm_enabled(receipt, false, false).await,
        Err(TeamError::BadRequest(_))
    ));
    assert!(populated.lock().unwrap().is_empty());
}

fn build_service_with_repo_and_broker(
    team_repo: MockTeamRepository,
    event_broker: RecordingEventBroker,
) -> impl TeamService {
    TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker)
    .with_owned_entity_cleanup(RecordingOwnedEntityCleanup::default())
}

fn build_service_with_team(
    team: Team,
) -> (
    impl TeamService,
    Arc<Mutex<Vec<(uuid::Uuid, String, TeamRole)>>>,
    Arc<Mutex<Vec<(uuid::Uuid, Option<String>, Option<String>)>>>,
) {
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let team_repo =
        MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls).with_team(team);
    let role_calls = team_repo.patch_team_user_role_calls.clone();
    let name_calls = team_repo.patch_team_name_calls.clone();
    let notification_ingress = Arc::new(MockNotificationIngress::new(HashSet::new()));
    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        notification_ingress,
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );
    (service, role_calls, name_calls)
}

/// Attempting to assign the Owner role via patch_team is rejected.
#[tokio::test]
async fn test_patch_team_rejects_owner_role_assignment() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned();
    let team = Team::new(
        team_id,
        "Test Team".to_string(),
        "TEST_TEAM".to_string(),
        owner_id,
        false,
        false,
    );

    let (service, role_calls, name_calls) = build_service_with_team(team);

    let req = PatchTeamRequest {
        member_crm_access: None,
        name: Some("New Name".to_string()),
        slug: Some("new-team".to_string()),
        user_role_updates: Some(vec![PatchTeamUserRole {
            team_user_id: MacroUserIdStr::parse_from_str("macro|member@example.com")
                .unwrap()
                .into_owned(),
            role: TeamRole::Owner,
        }]),
        default_link_share: None,
        language: None,
        prevent_completing_blocked_tasks: None,
    };

    let receipt = test_team_receipt::<AdminTeamRole>(
        team_id,
        &MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap(),
    );
    let err = service.patch_team(receipt, &req).await.err().unwrap();
    assert!(matches!(err, TeamError::BadRequest(_)));
    assert!(role_calls.lock().unwrap().is_empty());
    assert!(name_calls.lock().unwrap().is_empty());
}

/// Attempting to modify the team owner's role via patch_team is rejected.
#[tokio::test]
async fn test_patch_team_rejects_owner_downgrade() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned();
    let team = Team::new(
        team_id,
        "Test Team".to_string(),
        "TEST_TEAM".to_string(),
        owner_id.clone(),
        false,
        false,
    );

    let (service, role_calls, name_calls) = build_service_with_team(team);

    let req = PatchTeamRequest {
        member_crm_access: None,
        name: None,
        slug: None,
        user_role_updates: Some(vec![PatchTeamUserRole {
            team_user_id: owner_id.clone(),
            role: TeamRole::Member,
        }]),
        default_link_share: None,
        language: None,
        prevent_completing_blocked_tasks: None,
    };

    let receipt = test_team_receipt::<AdminTeamRole>(team_id, &owner_id);
    let err = service.patch_team(receipt, &req).await.err().unwrap();
    assert!(matches!(err, TeamError::BadRequest(_)));
    assert!(role_calls.lock().unwrap().is_empty());
    assert!(name_calls.lock().unwrap().is_empty());
}

/// Valid role updates are applied and the team name is also updated.
#[tokio::test]
async fn test_patch_team_applies_role_updates_and_name() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com")
        .unwrap()
        .into_owned();
    let admin_id = MacroUserIdStr::parse_from_str("macro|admin@example.com")
        .unwrap()
        .into_owned();
    let team = Team::new(
        team_id,
        "Old Name".to_string(),
        "OLD_NAME".to_string(),
        owner_id.clone(),
        false,
        false,
    );

    let (service, role_calls, name_calls) = build_service_with_team(team);

    let req = PatchTeamRequest {
        member_crm_access: None,
        name: Some("New Name".to_string()),
        slug: Some("new-team slug".to_string()),
        user_role_updates: Some(vec![
            PatchTeamUserRole {
                team_user_id: member_id.clone(),
                role: TeamRole::Admin,
            },
            PatchTeamUserRole {
                team_user_id: admin_id.clone(),
                role: TeamRole::Member,
            },
        ]),
        default_link_share: None,
        language: None,
        prevent_completing_blocked_tasks: None,
    };

    let receipt = test_team_receipt::<AdminTeamRole>(team_id, &owner_id);
    service.patch_team(receipt, &req).await.unwrap();

    let role_calls = role_calls.lock().unwrap();
    assert_eq!(role_calls.len(), 2);
    assert_eq!(
        role_calls[0],
        (team_id, member_id.as_ref().to_string(), TeamRole::Admin)
    );
    assert_eq!(
        role_calls[1],
        (team_id, admin_id.as_ref().to_string(), TeamRole::Member)
    );

    let name_calls = name_calls.lock().unwrap();
    assert_eq!(name_calls.len(), 1);
    assert_eq!(
        name_calls[0],
        (
            team_id,
            Some("New Name".to_string()),
            Some("new-team slug".to_string())
        )
    );
}

/// Empty user_role_updates vec is a no-op for roles but still applies name.
#[tokio::test]
async fn test_patch_team_empty_role_updates() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned();
    let team = Team::new(
        team_id,
        "Old Name".to_string(),
        "OLD_NAME".to_string(),
        owner_id.clone(),
        false,
        false,
    );

    let (service, role_calls, name_calls) = build_service_with_team(team);

    let req = PatchTeamRequest {
        member_crm_access: None,
        name: Some("New Name".to_string()),
        slug: None,
        user_role_updates: Some(Vec::new()),
        default_link_share: None,
        language: None,
        prevent_completing_blocked_tasks: None,
    };

    let receipt = test_team_receipt::<AdminTeamRole>(team_id, &owner_id);
    service.patch_team(receipt, &req).await.unwrap();

    assert!(role_calls.lock().unwrap().is_empty());
    let name_calls = name_calls.lock().unwrap();
    assert_eq!(name_calls.len(), 1);
    assert_eq!(name_calls[0], (team_id, Some("New Name".to_string()), None));
}

#[tokio::test]
async fn test_patch_team_metadata_publishes_updated_with_omitted_fields() {
    let team_id = uuid::Uuid::from_u128(801);
    let actor = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let broker = RecordingEventBroker::default();
    let service = build_service_with_repo_and_broker(
        MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new()))),
        broker.clone(),
    );
    let request = PatchTeamRequest {
        member_crm_access: None,
        name: Some("Renamed".to_string()),
        slug: None,
        user_role_updates: None,
        default_link_share: None,
        language: None,
        prevent_completing_blocked_tasks: None,
    };

    service
        .patch_team(
            test_team_receipt::<AdminTeamRole>(team_id, &actor),
            &request,
        )
        .await
        .unwrap();

    let events = broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.updated");
    let metadata = &events[0].envelope["metadata"];
    assert_eq!(metadata["actor_user_id"], actor.as_ref());
    assert_eq!(metadata["name"], "Renamed");
    assert!(metadata["slug"].is_null());
}

#[tokio::test]
async fn test_patch_team_role_only_publishes_previous_role_without_updated_event() {
    let team_id = uuid::Uuid::from_u128(802);
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mut repo = MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())))
        .with_team(Team::new(
            team_id,
            "Team".to_string(),
            "team".to_string(),
            owner.clone().into_owned(),
            false,
            false,
        ));
    repo.team_members = vec![make_team_member(team_id, member.as_ref(), TeamRole::Member)];
    let broker = RecordingEventBroker::default();
    let service = build_service_with_repo_and_broker(repo, broker.clone());
    let request = PatchTeamRequest {
        member_crm_access: None,
        name: None,
        slug: None,
        user_role_updates: Some(vec![PatchTeamUserRole {
            team_user_id: member.clone().into_owned(),
            role: TeamRole::Admin,
        }]),
        default_link_share: None,
        language: None,
        prevent_completing_blocked_tasks: None,
    };

    service
        .patch_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner),
            &request,
        )
        .await
        .unwrap();

    let events = broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.member_role_changed");
    let metadata = &events[0].envelope["metadata"];
    assert_eq!(metadata["previous_role"], "member");
    assert_eq!(metadata["role"], "admin");
    assert_eq!(metadata["actor_user_id"], owner.as_ref());
}

#[tokio::test]
async fn test_patch_team_partial_role_failure_keeps_ordered_success_events() {
    let team_id = uuid::Uuid::from_u128(803);
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let first = MacroUserIdStr::parse_from_str("macro|first@example.com").unwrap();
    let second = MacroUserIdStr::parse_from_str("macro|second@example.com").unwrap();
    let mut repo = MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())))
        .with_team(Team::new(
            team_id,
            "Team".to_string(),
            "team".to_string(),
            owner.clone().into_owned(),
            false,
            false,
        ));
    repo.team_members = vec![
        make_team_member(team_id, first.as_ref(), TeamRole::Member),
        make_team_member(team_id, second.as_ref(), TeamRole::Admin),
    ];
    repo.fail_patch_team_user_role_at = Some(2);
    let broker = RecordingEventBroker::default();
    let service = build_service_with_repo_and_broker(repo, broker.clone());
    let request = PatchTeamRequest {
        member_crm_access: None,
        name: None,
        slug: None,
        user_role_updates: Some(vec![
            PatchTeamUserRole {
                team_user_id: first.clone().into_owned(),
                role: TeamRole::Admin,
            },
            PatchTeamUserRole {
                team_user_id: second.clone().into_owned(),
                role: TeamRole::Member,
            },
        ]),
        default_link_share: None,
        language: None,
        prevent_completing_blocked_tasks: None,
    };

    assert!(
        service
            .patch_team(
                test_team_receipt::<AdminTeamRole>(team_id, &owner),
                &request
            )
            .await
            .is_err()
    );

    let events = broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["metadata"]["member_id"], first.as_ref());
}

#[tokio::test]
async fn test_patch_team_repository_failure_does_not_publish_updated() {
    let team_id = uuid::Uuid::from_u128(804);
    let actor = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let mut repo = MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())));
    repo.fail_patch_team = true;
    let broker = RecordingEventBroker::default();
    let service = build_service_with_repo_and_broker(repo, broker.clone());
    let request = PatchTeamRequest {
        member_crm_access: None,
        name: Some("Renamed".to_string()),
        slug: None,
        user_role_updates: None,
        default_link_share: None,
        language: None,
        prevent_completing_blocked_tasks: None,
    };

    assert!(
        service
            .patch_team(
                test_team_receipt::<AdminTeamRole>(team_id, &actor),
                &request
            )
            .await
            .is_err()
    );
    assert!(broker.events().is_empty());
}

#[tokio::test]
async fn test_toggle_auto_join_domain_publishes_enabled_and_disabled_states() {
    let team_id = uuid::Uuid::from_u128(805);
    let actor = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();

    for expected_domain in [Some("example.com".to_string()), None] {
        let mut repo =
            MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())));
        repo.auto_join_toggle_result = expected_domain.clone();
        let broker = RecordingEventBroker::default();
        let service = build_service_with_repo_and_broker(repo, broker.clone());

        let result = service
            .toggle_auto_join_domain(test_team_receipt::<AdminTeamRole>(team_id, &actor))
            .await
            .unwrap();

        assert_eq!(result, expected_domain);
        let events = broker.events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].envelope["event_type"],
            "team.auto_join_domain_toggled"
        );
        assert_eq!(
            events[0].envelope["metadata"]["auto_join_domain"],
            serde_json::to_value(expected_domain).unwrap()
        );
        assert_eq!(
            events[0].envelope["metadata"]["actor_user_id"],
            actor.as_ref()
        );
    }
}

#[tokio::test]
async fn test_toggle_auto_join_domain_failure_does_not_publish_event() {
    let team_id = uuid::Uuid::from_u128(806);
    let actor = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let mut repo = MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())));
    repo.fail_auto_join_toggle = true;
    let broker = RecordingEventBroker::default();
    let service = build_service_with_repo_and_broker(repo, broker.clone());

    assert!(
        service
            .toggle_auto_join_domain(test_team_receipt::<AdminTeamRole>(team_id, &actor))
            .await
            .is_err()
    );
    assert!(broker.events().is_empty());
}

#[tokio::test]
async fn test_delete_team_publishes_single_event_with_member_snapshot() {
    let team_id = uuid::Uuid::from_u128(807);
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mut repo = MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())));
    repo.team_members = vec![
        make_team_member(team_id, owner.as_ref(), TeamRole::Owner),
        make_team_member(team_id, member.as_ref(), TeamRole::Member),
    ];
    let broker = RecordingEventBroker::default();
    let service = build_service_with_repo_and_broker(repo, broker.clone());

    service
        .delete_team(test_team_receipt::<OwnerTeamRole>(team_id, &owner))
        .await
        .unwrap();

    let events = broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.deleted");
    let metadata = &events[0].envelope["metadata"];
    assert_eq!(metadata["actor_user_id"], owner.as_ref());
    assert_eq!(
        metadata["member_user_ids"],
        serde_json::json!([owner.as_ref(), member.as_ref()])
    );
}

#[tokio::test]
async fn test_delete_team_repository_failures_do_not_publish_event() {
    let team_id = uuid::Uuid::from_u128(808);
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();

    for failure_step in 0..3 {
        let mut repo =
            MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())));
        repo.team_members = vec![make_team_member(team_id, owner.as_ref(), TeamRole::Owner)];
        repo.fail_get_all_team_members = failure_step == 0;
        repo.fail_team_subscription_id_lookup = failure_step == 1;
        repo.fail_delete_team = failure_step == 2;
        let broker = RecordingEventBroker::default();
        let service = build_service_with_repo_and_broker(repo, broker.clone());

        assert!(
            service
                .delete_team(test_team_receipt::<OwnerTeamRole>(team_id, &owner))
                .await
                .is_err()
        );
        assert!(broker.events().is_empty());
    }
}

fn account_deletion_team(team_id: uuid::Uuid, owner: &MacroUserIdStr<'_>) -> Team {
    Team::new(
        team_id,
        "Team".to_string(),
        "team".to_string(),
        owner.clone().into_owned(),
        false,
        false,
    )
}

#[tokio::test]
async fn remove_user_from_all_teams_deletes_the_team_the_user_owns() {
    let team_id = uuid::Uuid::from_u128(809);
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mut repo = MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())));
    repo.user_teams = vec![account_deletion_team(team_id, &owner)];
    repo.team_members = vec![
        make_team_member(team_id, owner.as_ref(), TeamRole::Owner),
        make_team_member(team_id, member.as_ref(), TeamRole::Member),
    ];
    let delete_team_calls = repo.delete_team_calls.clone();
    let remove_user_calls = repo.remove_user_calls.clone();
    let broker = RecordingEventBroker::default();
    let service = build_service_with_repo_and_broker(repo, broker.clone());

    service.remove_user_from_all_teams(&owner).await.unwrap();

    assert_eq!(*delete_team_calls.lock().unwrap(), vec![team_id]);
    assert_eq!(*remove_user_calls.lock().unwrap(), 0);
    let events = broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.deleted");
    let metadata = &events[0].envelope["metadata"];
    assert_eq!(metadata["actor_user_id"], owner.as_ref());
    assert_eq!(
        metadata["member_user_ids"],
        serde_json::json!([owner.as_ref(), member.as_ref()])
    );
}

#[tokio::test]
async fn remove_user_from_all_teams_leaves_the_team_the_user_belongs_to() {
    let team_id = uuid::Uuid::from_u128(810);
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mut repo = MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())));
    repo.user_teams = vec![account_deletion_team(team_id, &owner)];
    repo.removed_member = Some(make_team_member(team_id, member.as_ref(), TeamRole::Member));
    let delete_team_calls = repo.delete_team_calls.clone();
    let remove_user_calls = repo.remove_user_calls.clone();
    let broker = RecordingEventBroker::default();
    let service = build_service_with_repo_and_broker(repo, broker.clone());

    service.remove_user_from_all_teams(&member).await.unwrap();

    assert!(delete_team_calls.lock().unwrap().is_empty());
    assert_eq!(*remove_user_calls.lock().unwrap(), 1);
    let events = broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.member_removed");
    let metadata = &events[0].envelope["metadata"];
    assert_eq!(metadata["member_id"], member.as_ref());
    assert_eq!(metadata["removed_by"], member.as_ref());
}

#[tokio::test]
async fn remove_user_from_all_teams_treats_a_vanished_membership_as_left() {
    let team_id = uuid::Uuid::from_u128(812);
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mut repo = MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())));
    repo.user_teams = vec![account_deletion_team(team_id, &owner)];
    // No `removed_member`: the repository reports the user is no longer on the team.
    let remove_user_calls = repo.remove_user_calls.clone();
    let broker = RecordingEventBroker::default();
    let service = build_service_with_repo_and_broker(repo, broker.clone());

    service.remove_user_from_all_teams(&member).await.unwrap();

    assert_eq!(*remove_user_calls.lock().unwrap(), 1);
    assert!(broker.events().is_empty());
}

#[tokio::test]
async fn remove_user_from_all_teams_without_a_team_changes_nothing() {
    let user = MacroUserIdStr::parse_from_str("macro|solo@example.com").unwrap();
    let repo = MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())));
    let delete_team_calls = repo.delete_team_calls.clone();
    let remove_user_calls = repo.remove_user_calls.clone();
    let broker = RecordingEventBroker::default();
    let service = build_service_with_repo_and_broker(repo, broker.clone());

    service.remove_user_from_all_teams(&user).await.unwrap();

    assert!(delete_team_calls.lock().unwrap().is_empty());
    assert_eq!(*remove_user_calls.lock().unwrap(), 0);
    assert!(broker.events().is_empty());
}

#[tokio::test]
async fn remove_user_from_all_teams_surfaces_owned_team_deletion_failures() {
    let team_id = uuid::Uuid::from_u128(811);
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mut repo = MockTeamRepository::new(Vec::new(), "Team", Arc::new(Mutex::new(Vec::new())));
    repo.user_teams = vec![account_deletion_team(team_id, &owner)];
    repo.team_members = vec![make_team_member(team_id, owner.as_ref(), TeamRole::Owner)];
    repo.fail_delete_team = true;
    let broker = RecordingEventBroker::default();
    let service = build_service_with_repo_and_broker(repo, broker.clone());

    assert!(matches!(
        service.remove_user_from_all_teams(&owner).await,
        Err(RemoveUserFromAllTeamsError::DeleteTeam(_))
    ));
    assert!(broker.events().is_empty());
}

#[tokio::test]
async fn test_invite_users_to_team_backfills_legacy_team_subscription() {
    let team_id = uuid::Uuid::from_u128(42);
    let invite_id = uuid::Uuid::from_u128(420);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_backfill_invite".parse().unwrap();

    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(
        vec![make_invite("alice@example.com", invite_id, team_id)],
        "Legacy Team",
        mark_sent_calls,
    )
    .with_team(Team::new(
        team_id,
        "Legacy Team".to_string(),
        "legacy-team".to_string(),
        owner_id.clone().into_owned(),
        false,
        false,
    ));
    team_repo.team_payment_status = false;
    team_repo.team_subscription_id = None;
    team_repo.stripe_customer_id = Some("cus_backfill_invite".parse().unwrap());
    let subscription_update_calls = team_repo.subscription_update_calls.clone();
    let payment_update_calls = team_repo.payment_update_calls.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        ..Default::default()
    };
    let convert_calls = customer_repo.convert_calls.clone();

    let notification_ingress = Arc::new(MockNotificationIngress::new(HashSet::new()));
    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        notification_ingress,
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let invites = vec![
        Email::parse_from_str("alice@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invites.as_slice()).unwrap();
    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &owner_id);

    service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap();

    assert_eq!(
        *convert_calls.lock().unwrap(),
        vec![(
            (subscription_id.to_string()),
            team_id,
            owner_id.as_ref().to_string()
        )]
    );
    assert_eq!(
        *subscription_update_calls.lock().unwrap(),
        vec![(team_id, subscription_id.to_string())]
    );
    assert_eq!(*payment_update_calls.lock().unwrap(), vec![(team_id, true)]);
}

#[tokio::test]
async fn invite_users_to_team_fails_when_the_owners_subscription_lookup_fails() {
    let team_id = uuid::Uuid::from_u128(43);
    let invite_id = uuid::Uuid::from_u128(430);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();

    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(
        vec![make_invite("alice@example.com", invite_id, team_id)],
        "Legacy Team",
        mark_sent_calls,
    )
    .with_team(Team::new(
        team_id,
        "Legacy Team".to_string(),
        "legacy-team".to_string(),
        owner_id.clone().into_owned(),
        false,
        false,
    ));
    team_repo.team_payment_status = false;
    team_repo.team_subscription_id = None;
    team_repo.stripe_customer_id = Some("cus_backfill_invite".parse().unwrap());
    let invitation_persistence_calls = team_repo.invite_users_to_team_calls.clone();
    let payment_update_calls = team_repo.payment_update_calls.clone();

    let customer_repo = MockCustomerRepository {
        fail_subscription_lookup: true,
        ..Default::default()
    };
    let convert_calls = customer_repo.convert_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let invites = vec![
        Email::parse_from_str("alice@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invites.as_slice()).unwrap();
    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &owner_id);

    let err = service
        .invite_users_to_team(receipt, invites, false)
        .await
        .err()
        .unwrap();

    assert!(matches!(
        err,
        InviteUsersToTeamError::CustomerError(CustomerError::StorageLayerError(_))
    ));
    assert_eq!(*invitation_persistence_calls.lock().unwrap(), 0);
    assert!(convert_calls.lock().unwrap().is_empty());
    assert!(payment_update_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn join_team_enterprise_bypasses_billing_and_preserves_membership_side_effects() {
    let team_id = uuid::Uuid::from_u128(45);
    let invite_id = uuid::Uuid::from_u128(450);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository = make_enterprise_join_team_repository(team_id, invite_id, &user_id);
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    );

    let member = service.join_team(&invite_id, &user_id).await.unwrap();

    assert_eq!(member.team_id, team_id);
    assert_eq!(member.user_id, user_id);
    assert_eq!(
        *team_repository
            .enterprise_status_lookup_calls
            .lock()
            .unwrap(),
        1
    );
    assert_eq!(*team_repository.rollback_accept_calls.lock().unwrap(), 0);
    assert_no_enterprise_join_team_billing_calls(&team_repository, &customer_repository);
    assert_eq!(
        *roles_service.upsert_calls.lock().unwrap(),
        vec![(
            user_id.as_ref().to_string(),
            vec![RoleId::TeamSubscriber, RoleId::SubOpus]
        )]
    );
    assert!(roles_service.remove_calls.lock().unwrap().is_empty());
    assert_eq!(
        *channels_repository.auto_join_calls.lock().unwrap(),
        vec![(team_id, user_id.as_ref().to_string())]
    );
    assert!(channels_repository.leave_calls.lock().unwrap().is_empty());
    assert_eq!(
        *crm_enqueuer.populated.lock().unwrap(),
        vec![user_id.as_ref().to_string()]
    );
    assert_eq!(
        *events.lock().unwrap(),
        vec![TeamAnalyticsEvent::TeamJoined {
            team_id,
            team_invite_id: invite_id,
            member_id: user_id.clone().into_owned(),
            role: TeamRole::Member,
        }]
    );
}

#[tokio::test]
async fn join_team_enterprise_rolls_back_accepted_invite_when_role_assignment_fails() {
    let team_id = uuid::Uuid::from_u128(46);
    let invite_id = uuid::Uuid::from_u128(460);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository = make_enterprise_join_team_repository(team_id, invite_id, &user_id);
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService {
        fail_upsert: true,
        ..Default::default()
    };
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    );

    let error = service.join_team(&invite_id, &user_id).await.unwrap_err();

    assert!(matches!(error, JoinTeamError::AddRolesToUserError(_)));
    assert_eq!(
        *team_repository
            .enterprise_status_lookup_calls
            .lock()
            .unwrap(),
        1
    );
    assert_eq!(*team_repository.rollback_accept_calls.lock().unwrap(), 1);
    assert_no_enterprise_join_team_billing_calls(&team_repository, &customer_repository);
    assert_eq!(roles_service.upsert_calls.lock().unwrap().len(), 1);
    assert!(roles_service.remove_calls.lock().unwrap().is_empty());
    assert!(
        channels_repository
            .auto_join_calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(crm_enqueuer.populated.lock().unwrap().is_empty());
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn join_team_enterprise_rolls_back_roles_and_invite_when_channel_add_fails() {
    let team_id = uuid::Uuid::from_u128(47);
    let invite_id = uuid::Uuid::from_u128(470);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository = make_enterprise_join_team_repository(team_id, invite_id, &user_id);
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService {
        fail_auto_join: true,
        ..Default::default()
    };
    let roles_service = MockUserRolesAndPermissionsService::default();
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    );

    let error = service.join_team(&invite_id, &user_id).await.unwrap_err();

    assert!(matches!(error, JoinTeamError::TeamError(_)));
    assert_eq!(
        *team_repository
            .enterprise_status_lookup_calls
            .lock()
            .unwrap(),
        // Once to admit, once to undo: the undo reads the team's billing again.
        2
    );
    assert_eq!(*team_repository.rollback_accept_calls.lock().unwrap(), 1);
    assert_no_enterprise_join_team_billing_calls(&team_repository, &customer_repository);
    assert_eq!(roles_service.upsert_calls.lock().unwrap().len(), 1);
    assert_eq!(roles_service.remove_calls.lock().unwrap().len(), 1);
    assert_eq!(
        *channels_repository.auto_join_calls.lock().unwrap(),
        vec![(team_id, user_id.as_ref().to_string())]
    );
    assert!(crm_enqueuer.populated.lock().unwrap().is_empty());
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn join_team_enterprise_rolls_back_accepted_invite_when_status_read_fails() {
    let team_id = uuid::Uuid::from_u128(48);
    let invite_id = uuid::Uuid::from_u128(480);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mut team_repository = make_enterprise_join_team_repository(team_id, invite_id, &user_id);
    team_repository.fail_enterprise_status_lookup = true;
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    );

    let error = service.join_team(&invite_id, &user_id).await.unwrap_err();

    assert!(matches!(error, JoinTeamError::TeamError(_)));
    assert_eq!(
        *team_repository
            .enterprise_status_lookup_calls
            .lock()
            .unwrap(),
        1
    );
    assert_eq!(*team_repository.rollback_accept_calls.lock().unwrap(), 1);
    assert_no_enterprise_join_team_billing_calls(&team_repository, &customer_repository);
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
    assert!(roles_service.remove_calls.lock().unwrap().is_empty());
    assert!(
        channels_repository
            .auto_join_calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(crm_enqueuer.populated.lock().unwrap().is_empty());
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn join_team_rolls_back_accepted_invite_when_billing_lookup_fails() {
    let team_id = uuid::Uuid::from_u128(49);
    let invite_id = uuid::Uuid::from_u128(490);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();

    for (fail_payment_status, fail_subscription_id, expected_subscription_lookups) in
        [(true, false, 0), (false, true, 1)]
    {
        let mut team_repository =
            make_enterprise_join_team_repository(team_id, invite_id, &user_id);
        team_repository.enterprise = false;
        team_repository.fail_team_payment_status_lookup = fail_payment_status;
        team_repository.fail_team_subscription_id_lookup = fail_subscription_id;

        let service = TeamServiceImpl::new(
            team_repository.clone(),
            MockCustomerRepository::default(),
            RecordingChannelService::default(),
            MockUserRolesAndPermissionsService::default(),
            Arc::new(MockNotificationIngress::new(HashSet::new())),
            NoOpCrmEnqueuer,
            NoOpTeamCrmSettingsRepository,
        );

        let error = service.join_team(&invite_id, &user_id).await.unwrap_err();

        assert!(matches!(
            error,
            JoinTeamError::TeamError(TeamError::StorageLayerError(_))
        ));
        assert_eq!(*team_repository.rollback_accept_calls.lock().unwrap(), 1);
        assert_eq!(
            *team_repository
                .team_payment_status_lookup_calls
                .lock()
                .unwrap(),
            1
        );
        assert_eq!(
            *team_repository
                .team_subscription_id_lookup_calls
                .lock()
                .unwrap(),
            expected_subscription_lookups
        );
    }
}

#[tokio::test]
async fn test_join_team_backfills_legacy_team_subscription() {
    let team_id = uuid::Uuid::from_u128(43);
    let invite_id = uuid::Uuid::from_u128(430);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_backfill_join".parse().unwrap();

    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Legacy Team", mark_sent_calls)
        .with_team(Team::new(
            team_id,
            "Legacy Team".to_string(),
            "legacy-team".to_string(),
            owner_id.clone().into_owned(),
            false,
            false,
        ));
    team_repo.team_payment_status = false;
    team_repo.team_subscription_id = None;
    team_repo.stripe_customer_id = Some("cus_backfill_join".parse().unwrap());
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    let subscription_update_calls = team_repo.subscription_update_calls.clone();
    let payment_update_calls = team_repo.payment_update_calls.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        ..Default::default()
    };
    let convert_calls = customer_repo.convert_calls.clone();
    let increment_calls = customer_repo.increment_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    service.join_team(&invite_id, &user_id).await.unwrap();

    assert!(convert_calls.lock().unwrap().contains(&(
        subscription_id.to_string(),
        team_id,
        owner_id.as_ref().to_string()
    )));
    assert_eq!(
        *subscription_update_calls.lock().unwrap(),
        vec![(team_id, subscription_id.to_string())]
    );
    assert_eq!(*payment_update_calls.lock().unwrap(), vec![(team_id, true)]);
    assert_eq!(
        *increment_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
}

#[tokio::test]
async fn join_team_backfill_bills_the_members_already_on_the_team() {
    let team_id = uuid::Uuid::from_u128(45);
    let invite_id = uuid::Uuid::from_u128(450);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let existing = "macro|existing@example.com";
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Legacy Team", Default::default())
        .with_team(Team::new(
            team_id,
            "Legacy Team".to_string(),
            "legacy-team".to_string(),
            owner_id.clone().into_owned(),
            false,
            false,
        ))
        // The accepted invite already made the joiner a member.
        .with_team_members(vec![
            make_team_member(team_id, owner_id.as_ref(), TeamRole::Owner),
            make_team_member(team_id, existing, TeamRole::Member),
            make_team_member(team_id, user_id.as_ref(), TeamRole::Member),
        ]);
    team_repo.team_payment_status = false;
    team_repo.team_subscription_id = None;
    team_repo.stripe_customer_id = Some("cus_backfill_join".parse().unwrap());
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));

    // The owner's personal subscription bills the owner alone.
    let customer_repo = MockCustomerRepository {
        subscription_id: "sub_backfill_join".parse().unwrap(),
        ..MockCustomerRepository::billing([(SeatPlan::Premium, 1)])
    };
    let seat_sets = customer_repo.set_seat_count_calls.clone();
    let increment_calls = customer_repo.increment_calls.clone();
    let roles = MockUserRolesAndPermissionsService::default();
    let upserts = roles.upsert_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        roles,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    service.join_team(&invite_id, &user_id).await.unwrap();

    // The owner and the member already there are billed when the team
    // starts paying; the joiner's own join adds their seat.
    assert_eq!(
        *seat_sets.lock().unwrap(),
        vec![("sub_backfill_join".to_string(), SeatPlan::Premium, 2)]
    );
    assert_eq!(
        *increment_calls.lock().unwrap(),
        vec![("sub_backfill_join".to_string(), 1)]
    );
    let granted: Vec<String> = upserts
        .lock()
        .unwrap()
        .iter()
        .map(|(user, _)| user.clone())
        .collect();
    for user in [owner_id.as_ref(), existing, user_id.as_ref()] {
        assert!(granted.iter().any(|granted| granted == user), "{user}");
    }
}

#[tokio::test]
async fn test_join_team_rolls_back_accept_when_backfill_fails() {
    let team_id = uuid::Uuid::from_u128(44);
    let invite_id = uuid::Uuid::from_u128(440);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();

    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    // No `.with_team(...)`: the backfill's team lookup fails hard, which —
    // unlike the owner simply having no subscription - must still roll the
    // accepted invite back.
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Legacy Team", mark_sent_calls);
    team_repo.team_payment_status = false;
    team_repo.team_subscription_id = None;
    team_repo.stripe_customer_id = Some("cus_backfill_join".parse().unwrap());
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    let rollback_accept_calls = team_repo.rollback_accept_calls.clone();

    let customer_repo = MockCustomerRepository::default();
    let increment_calls = customer_repo.increment_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let err = service.join_team(&invite_id, &user_id).await.err().unwrap();

    assert!(matches!(err, JoinTeamError::TeamError(_)));
    assert_eq!(*rollback_accept_calls.lock().unwrap(), 1);
    assert!(increment_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_join_team_owner_without_subscription_joins_as_free_team() {
    let team_id = uuid::Uuid::from_u128(48);
    let invite_id = uuid::Uuid::from_u128(480);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();

    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Legacy Team", mark_sent_calls)
        .with_team(Team::new(
            team_id,
            "Legacy Team".to_string(),
            "legacy-team".to_string(),
            owner_id.into_owned(),
            false,
            false,
        ));
    // Legacy team whose owner has no active subscription: joining now
    // degrades to a free team instead of failing.
    team_repo.team_payment_status = false;
    team_repo.team_subscription_id = None;
    team_repo.stripe_customer_id = Some("cus_backfill_join".parse().unwrap());
    team_repo.seat_count = FORMER_FREE_MEMBER_LIMIT;
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    let rollback_accept_calls = team_repo.rollback_accept_calls.clone();

    let customer_repo = MockCustomerRepository {
        no_active_subscription: true,
        ..Default::default()
    };
    let increment_calls = customer_repo.increment_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let member = service.join_team(&invite_id, &user_id).await.unwrap();

    assert_eq!(member.team_id, team_id);
    assert_eq!(*rollback_accept_calls.lock().unwrap(), 0);
    assert!(increment_calls.lock().unwrap().is_empty());
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_join_team_owner_without_stripe_customer_joins_as_free_team() {
    let team_id = uuid::Uuid::from_u128(49);
    let invite_id = uuid::Uuid::from_u128(490);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();

    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Legacy Team", mark_sent_calls)
        .with_team(Team::new(
            team_id,
            "Legacy Team".to_string(),
            "legacy-team".to_string(),
            owner_id.into_owned(),
            false,
            false,
        ));
    team_repo.team_payment_status = false;
    team_repo.team_subscription_id = None;
    team_repo.stripe_customer_id = None;
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    let rollback_accept_calls = team_repo.rollback_accept_calls.clone();
    let payment_update_calls = team_repo.payment_update_calls.clone();

    let customer_repo = MockCustomerRepository::default();
    let subscription_lookup_calls = customer_repo.subscription_lookup_calls.clone();
    let increment_calls = customer_repo.increment_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let member = service.join_team(&invite_id, &user_id).await.unwrap();

    assert_eq!(member.team_id, team_id);
    assert_eq!(*rollback_accept_calls.lock().unwrap(), 0);
    assert_eq!(*subscription_lookup_calls.lock().unwrap(), 0);
    assert!(payment_update_calls.lock().unwrap().is_empty());
    assert!(increment_calls.lock().unwrap().is_empty());
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_join_team_rolls_back_accept_when_the_subscription_lookup_fails() {
    let team_id = uuid::Uuid::from_u128(50);
    let invite_id = uuid::Uuid::from_u128(500);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();

    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Legacy Team", mark_sent_calls)
        .with_team(Team::new(
            team_id,
            "Legacy Team".to_string(),
            "legacy-team".to_string(),
            owner_id.into_owned(),
            false,
            false,
        ));
    team_repo.team_payment_status = false;
    team_repo.team_subscription_id = None;
    team_repo.stripe_customer_id = Some("cus_backfill_join".parse().unwrap());
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    let rollback_accept_calls = team_repo.rollback_accept_calls.clone();

    let customer_repo = MockCustomerRepository {
        fail_subscription_lookup: true,
        ..Default::default()
    };
    let increment_calls = customer_repo.increment_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let err = service.join_team(&invite_id, &user_id).await.err().unwrap();

    assert!(matches!(
        err,
        JoinTeamError::CustomerError(CustomerError::StorageLayerError(_))
    ));
    assert_eq!(*rollback_accept_calls.lock().unwrap(), 1);
    assert!(increment_calls.lock().unwrap().is_empty());
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_join_team_increments_customer_seat_count() {
    let team_id = uuid::Uuid::from_u128(1);
    let invite_id = uuid::Uuid::from_u128(2);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let rollback_accept_calls = team_repo.rollback_accept_calls.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        ..Default::default()
    };
    let increment_calls = customer_repo.increment_calls.clone();
    let decrement_calls = customer_repo.decrement_calls.clone();

    let channels_repo = RecordingChannelService::default();
    let add_channel_calls = channels_repo.auto_join_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let upsert_role_calls = roles_service.upsert_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        channels_repo,
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    service.join_team(&invite_id, &user_id).await.unwrap();

    assert_eq!(
        *increment_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert!(decrement_calls.lock().unwrap().is_empty());
    assert_eq!(*rollback_accept_calls.lock().unwrap(), 0);
    assert_eq!(
        *add_channel_calls.lock().unwrap(),
        vec![(team_id, user_id.as_ref().to_string())]
    );
    assert_eq!(upsert_role_calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn joining_an_annual_team_bills_and_records_a_business_seat() {
    let team_id = uuid::Uuid::from_u128(1);
    let invite_id = uuid::Uuid::from_u128(2);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let plan_calls = team_repo.patch_team_member_plan_calls.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        interval: crate::domain::model::BillingCadence::Year,
        ..Default::default()
    };
    let seat_changes = customer_repo.seat_plan_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let upsert_role_calls = roles_service.upsert_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    service.join_team(&invite_id, &user_id).await.unwrap();

    assert_eq!(
        *plan_calls.lock().unwrap(),
        vec![(team_id, user_id.as_ref().to_string(), SeatPlan::Business)]
    );
    assert_eq!(
        *seat_changes.lock().unwrap(),
        vec![(subscription_id.to_string(), SeatPlan::Business, 1)]
    );
    assert_eq!(
        *upsert_role_calls.lock().unwrap(),
        vec![(
            user_id.as_ref().to_string(),
            vec![RoleId::TeamSubscriber, RoleId::SubBusiness]
        )]
    );
}

#[tokio::test]
async fn team_analytics_join_team_emits_joined_event_with_team_id() {
    let team_id = uuid::Uuid::from_u128(321);
    let invite_id = uuid::Uuid::from_u128(322);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let customer_repo = MockCustomerRepository {
        subscription_id,
        ..Default::default()
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let service = build_service_with_analytics(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        MockTeamAnalytics::new(events.clone()),
    );

    service.join_team(&invite_id, &user_id).await.unwrap();

    let events = events.lock().unwrap();
    assert_eq!(events.len(), 1);
    match &events[0] {
        TeamAnalyticsEvent::TeamJoined {
            team_id: event_team_id,
            team_invite_id,
            member_id,
            role,
        } => {
            assert_eq!(*event_team_id, team_id);
            assert_eq!(*team_invite_id, invite_id);
            assert_eq!(member_id.as_ref(), user_id.as_ref());
            assert_eq!(*role, TeamRole::Member);
        }
        event => panic!("unexpected event: {event:?}"),
    }
}

#[tokio::test]
async fn team_event_invite_join_uses_accepted_invite_snapshot() {
    let team_id = uuid::Uuid::from_u128(333);
    let invite_id = uuid::Uuid::from_u128(334);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository = make_enterprise_join_team_repository(team_id, invite_id, &user_id);
    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new(
        team_repository,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        RecordingCrmEnqueuer::failing(),
        NoOpTeamCrmSettingsRepository,
    )
    .with_contacts_enqueuer(RecordingContactsEnqueuer::failing())
    .with_event_broker(event_broker.clone());

    service.join_team(&invite_id, &user_id).await.unwrap();

    let events = event_broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].topic, "macro.teams");
    assert_eq!(events[0].key, team_id.to_string());
    assert_eq!(events[0].envelope["event_type"], "team.member_joined");
    let metadata = &events[0].envelope["metadata"];
    assert_eq!(metadata["team_id"], team_id.to_string());
    assert_eq!(metadata["member_id"], user_id.as_ref());
    assert_eq!(metadata["teammate_ids"], serde_json::json!([]));
    assert_eq!(metadata["role"], "member");
    assert_eq!(metadata["join_method"]["type"], "invite_accepted");
    assert_eq!(metadata["join_method"]["invite_id"], invite_id.to_string());
    assert_eq!(
        metadata["join_method"]["invited_by"],
        "macro|owner@example.com"
    );
}

#[tokio::test]
async fn accepting_an_invite_rewards_the_inviter_once_per_invite() {
    let team_id = uuid::Uuid::from_u128(335);
    let invite_id = uuid::Uuid::from_u128(336);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository = make_enterprise_join_team_repository(team_id, invite_id, &user_id);
    let rewarder = Arc::new(RecordingInviteRewarder::default());
    let service = TeamServiceImpl::new(
        team_repository,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_invite_rewarder(rewarder.clone());

    service.join_team(&invite_id, &user_id).await.unwrap();

    let events = rewarder.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].inviter.as_ref(), "macro|owner@example.com");
    assert_eq!(events[0].joined, user_id);
    assert_eq!(events[0].event_key, format!("team-invite:{invite_id}"));
}

#[tokio::test]
async fn test_join_team_rolls_back_accept_when_customer_increment_fails() {
    let team_id = uuid::Uuid::from_u128(1);
    let invite_id = uuid::Uuid::from_u128(2);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let rollback_accept_calls = team_repo.rollback_accept_calls.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        fail_increment: true,
        ..Default::default()
    };
    let increment_calls = customer_repo.increment_calls.clone();
    let channels_repo = RecordingChannelService::default();
    let add_channel_calls = channels_repo.auto_join_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let upsert_role_calls = roles_service.upsert_calls.clone();

    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        channels_repo,
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker.clone());

    let err = service.join_team(&invite_id, &user_id).await.err().unwrap();

    assert!(matches!(err, JoinTeamError::CustomerError(_)));
    assert!(event_broker.events().is_empty());
    assert_eq!(
        *increment_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert_eq!(*rollback_accept_calls.lock().unwrap(), 1);
    assert!(add_channel_calls.lock().unwrap().is_empty());
    assert!(upsert_role_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_remove_user_from_team_decrements_customer_seat_count() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.removed_member = Some(TeamMember {
        team_id,
        user_id: member_id.clone().into_owned(),
        role: TeamRole::Member,
        plan: SeatPlan::Premium,
    });
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let rollback_remove_calls = team_repo.rollback_remove_calls.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        ..Default::default()
    };
    let increment_calls = customer_repo.increment_calls.clone();
    let decrement_calls = customer_repo.decrement_calls.clone();

    let channels_repo = RecordingChannelService::default();
    let remove_channel_calls = channels_repo.leave_calls.clone();
    let ensure_dms_calls = channels_repo.ensure_dms_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let remove_role_calls = roles_service.remove_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        channels_repo,
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap();

    assert_eq!(
        *decrement_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert!(increment_calls.lock().unwrap().is_empty());
    assert_eq!(*rollback_remove_calls.lock().unwrap(), 0);
    assert_eq!(
        *remove_channel_calls.lock().unwrap(),
        vec![(team_id, member_id.as_ref().to_string())]
    );
    assert_eq!(remove_role_calls.lock().unwrap().len(), 1);
    assert!(ensure_dms_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn remove_user_from_team_releases_open_seat_before_returning() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.removed_member = Some(TeamMember {
        team_id,
        user_id: member_id.clone().into_owned(),
        role: TeamRole::Member,
        plan: SeatPlan::Premium,
    });
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let rollback_remove_calls = team_repo.rollback_remove_calls.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        ..Default::default()
    };
    let increment_calls = customer_repo.increment_calls.clone();
    let decrement_calls = customer_repo.decrement_calls.clone();

    let channels_repo = RecordingChannelService::default();
    let remove_channel_calls = channels_repo.leave_calls.clone();
    let ensure_dms_calls = channels_repo.ensure_dms_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let event_broker = RecordingEventBroker::default();
    let open_seat_release = RecordingOpenSeatRelease {
        published: event_broker.recorded_events(),
        ..Default::default()
    };

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        channels_repo,
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker.clone())
    .with_open_seat_release(open_seat_release.clone());

    service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap();

    assert_eq!(
        open_seat_release.releases(),
        vec![(team_id, member_id.clone().into_owned())]
    );
    assert_eq!(open_seat_release.published_before(), vec![0]);
    let published = event_broker.events();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].envelope["event_type"], "team.member_removed");
    assert_eq!(
        published[0].envelope["metadata"]["member_id"],
        member_id.as_ref()
    );
    assert_eq!(
        published[0].envelope["metadata"]["team_id"],
        team_id.to_string()
    );
    assert_eq!(
        *decrement_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert!(increment_calls.lock().unwrap().is_empty());
    assert_eq!(*rollback_remove_calls.lock().unwrap(), 0);
    assert_eq!(
        *remove_channel_calls.lock().unwrap(),
        vec![(team_id, member_id.as_ref().to_string())]
    );
    assert_eq!(
        *roles_service.remove_calls.lock().unwrap(),
        vec![(
            member_id.as_ref().to_string(),
            vec![
                RoleId::TeamSubscriber,
                RoleId::SubOpus,
                RoleId::SubBusiness,
                RoleId::SubMax
            ]
        )]
    );
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
    assert!(ensure_dms_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn remove_user_from_team_restores_snapshotted_roles_when_release_fails() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let left_channel_ids = vec![uuid::Uuid::from_u128(42), uuid::Uuid::from_u128(43)];
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.removed_member = Some(TeamMember {
        team_id,
        user_id: member_id.clone().into_owned(),
        role: TeamRole::Member,
        plan: SeatPlan::Premium,
    });
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let rollback_remove_calls = team_repo.rollback_remove_calls.clone();
    team_repo.removed_member_crm_access = false;
    let rolled_back_crm_access = team_repo.rolled_back_crm_access.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        ..Default::default()
    };
    let channels_repo = RecordingChannelService {
        leave_channel_ids: left_channel_ids.clone(),
        ..Default::default()
    };
    let roles_service = MockUserRolesAndPermissionsService::default();
    roles_service.roles.lock().unwrap().extend([
        RoleId::TeamSubscriber,
        RoleId::SubMax,
        RoleId::EmailTool,
    ]);
    let event_broker = RecordingEventBroker::default();
    let open_seat_release = RecordingOpenSeatRelease::failing();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo.clone(),
        channels_repo.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker.clone())
    .with_open_seat_release(open_seat_release.clone());

    let error = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap_err();

    assert!(matches!(error, RemoveUserFromTeamError::OpenSeatRelease(_)));
    assert_eq!(
        std::error::Error::source(&error).unwrap().to_string(),
        "open seat release failed"
    );
    assert_eq!(
        open_seat_release.releases(),
        vec![(team_id, member_id.clone().into_owned())]
    );
    assert_eq!(
        *roles_service.remove_calls.lock().unwrap(),
        vec![(
            member_id.as_ref().to_string(),
            vec![
                RoleId::TeamSubscriber,
                RoleId::SubOpus,
                RoleId::SubBusiness,
                RoleId::SubMax
            ]
        )]
    );
    assert_eq!(
        *roles_service.upsert_calls.lock().unwrap(),
        vec![(
            member_id.as_ref().to_string(),
            vec![RoleId::TeamSubscriber, RoleId::SubMax]
        )]
    );
    assert_eq!(
        *channels_repo.restore_calls.lock().unwrap(),
        vec![(member_id.as_ref().to_string(), left_channel_ids)]
    );
    assert_eq!(
        *customer_repo.seat_plan_calls.lock().unwrap(),
        vec![
            (subscription_id.to_string(), SeatPlan::Premium, 1),
            (subscription_id.to_string(), SeatPlan::Premium, 1),
        ]
    );
    assert_eq!(
        *customer_repo.increment_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert_eq!(*rollback_remove_calls.lock().unwrap(), 1);
    assert_eq!(*rolled_back_crm_access.lock().unwrap(), vec![false]);
    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn remove_user_from_team_does_not_release_seat_when_role_removal_fails() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let left_channel_ids = vec![uuid::Uuid::from_u128(11)];
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.removed_member = Some(TeamMember {
        team_id,
        user_id: member_id.clone().into_owned(),
        role: TeamRole::Member,
        plan: SeatPlan::Premium,
    });
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let rollback_remove_calls = team_repo.rollback_remove_calls.clone();
    team_repo.removed_member_crm_access = false;
    let rolled_back_crm_access = team_repo.rolled_back_crm_access.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        ..Default::default()
    };
    let channels_repo = RecordingChannelService {
        leave_channel_ids: left_channel_ids.clone(),
        ..Default::default()
    };
    let roles_service = MockUserRolesAndPermissionsService {
        fail_remove: true,
        ..Default::default()
    };
    roles_service
        .roles
        .lock()
        .unwrap()
        .insert(RoleId::TeamSubscriber);
    let open_seat_release = RecordingOpenSeatRelease::default();
    let event_broker = RecordingEventBroker::default();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo.clone(),
        channels_repo.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker.clone())
    .with_open_seat_release(open_seat_release.clone());

    let error = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        RemoveUserFromTeamError::RemoveRolesFromUserError(_)
    ));
    assert_eq!(
        *roles_service.remove_calls.lock().unwrap(),
        vec![(
            member_id.as_ref().to_string(),
            vec![
                RoleId::TeamSubscriber,
                RoleId::SubOpus,
                RoleId::SubBusiness,
                RoleId::SubMax
            ]
        )]
    );
    assert!(open_seat_release.releases().is_empty());
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
    assert_eq!(
        *channels_repo.restore_calls.lock().unwrap(),
        vec![(member_id.as_ref().to_string(), left_channel_ids)]
    );
    assert_eq!(
        *customer_repo.increment_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert_eq!(*rollback_remove_calls.lock().unwrap(), 1);
    assert_eq!(*rolled_back_crm_access.lock().unwrap(), vec![false]);
    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn remove_user_from_team_user_not_in_team_releases_seat_and_keeps_the_error() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    let rollback_remove_calls = team_repo.rollback_remove_calls.clone();
    let customer_repo = MockCustomerRepository::default();
    let channels_repo = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let open_seat_release = RecordingOpenSeatRelease::default();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo.clone(),
        channels_repo.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_open_seat_release(open_seat_release.clone());

    let error = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap_err();

    assert!(matches!(error, RemoveUserFromTeamError::UserNotInTeam));
    assert_eq!(
        open_seat_release.releases(),
        vec![(team_id, member_id.clone().into_owned())]
    );
    assert!(customer_repo.decrement_calls.lock().unwrap().is_empty());
    assert!(channels_repo.leave_calls.lock().unwrap().is_empty());
    assert!(roles_service.remove_calls.lock().unwrap().is_empty());
    assert_eq!(*rollback_remove_calls.lock().unwrap(), 0);
}

#[tokio::test]
async fn remove_user_from_team_user_not_in_team_returns_release_error_when_healing_fails() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    let open_seat_release = RecordingOpenSeatRelease::failing();

    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_open_seat_release(open_seat_release.clone());

    let error = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap_err();

    assert!(matches!(error, RemoveUserFromTeamError::OpenSeatRelease(_)));
    assert_eq!(
        std::error::Error::source(&error).unwrap().to_string(),
        "open seat release failed"
    );
    assert_eq!(
        open_seat_release.releases(),
        vec![(team_id, member_id.into_owned())]
    );
}

#[tokio::test]
async fn remove_user_from_team_owner_rejection_does_not_release_seat() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.reject_owner = true;
    let open_seat_release = RecordingOpenSeatRelease::default();
    let customer_repo = MockCustomerRepository::default();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo.clone(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_open_seat_release(open_seat_release.clone());

    let error = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &owner_id,
        )
        .await
        .unwrap_err();

    assert!(matches!(error, RemoveUserFromTeamError::CannotRemoveOwner));
    assert!(open_seat_release.releases().is_empty());
    assert!(customer_repo.decrement_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn remove_user_from_team_role_read_failure_leaves_membership_unchanged() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.removed_member = Some(TeamMember {
        team_id,
        user_id: member_id.clone().into_owned(),
        role: TeamRole::Member,
        plan: SeatPlan::Premium,
    });
    let remove_user_calls = team_repo.remove_user_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService {
        fail_get_roles: true,
        ..Default::default()
    };
    let open_seat_release = RecordingOpenSeatRelease::default();

    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_open_seat_release(open_seat_release.clone());

    let error = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        RemoveUserFromTeamError::RemoveRolesFromUserError(_)
    ));
    assert_eq!(error.to_string(), "Remove roles from user error");
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .to_string()
            .contains("get roles failed")
    );
    assert_eq!(*remove_user_calls.lock().unwrap(), 0);
    assert!(open_seat_release.releases().is_empty());
}

#[tokio::test]
async fn team_analytics_remove_user_from_team_emits_left_event_with_team_id() {
    let team_id = uuid::Uuid::from_u128(331);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.removed_member = Some(TeamMember {
        team_id,
        user_id: member_id.clone().into_owned(),
        role: TeamRole::Admin,
        plan: SeatPlan::Premium,
    });
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let customer_repo = MockCustomerRepository {
        subscription_id,
        ..Default::default()
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let service = build_service_with_analytics(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        MockTeamAnalytics::new(events.clone()),
    );

    service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap();

    let events = events.lock().unwrap();
    assert_eq!(events.len(), 1);
    match &events[0] {
        TeamAnalyticsEvent::TeamLeft {
            team_id: event_team_id,
            member_id: event_member_id,
            removed_by_id,
            role,
        } => {
            assert_eq!(*event_team_id, team_id);
            assert_eq!(event_member_id.as_ref(), member_id.as_ref());
            assert_eq!(removed_by_id.as_ref(), owner_id.as_ref());
            assert_eq!(*role, TeamRole::Admin);
        }
        event => panic!("unexpected event: {event:?}"),
    }
}

#[tokio::test]
async fn team_event_self_service_removal_uses_member_as_actor_and_previous_role() {
    let team_id = uuid::Uuid::from_u128(335);
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository =
        make_enterprise_remove_user_repository(team_id, &member_id, TeamRole::Admin);
    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new(
        team_repository,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        RecordingCrmEnqueuer::failing(),
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker.clone());

    service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &member_id),
            &member_id,
        )
        .await
        .unwrap();

    let events = event_broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.member_removed");
    let metadata = &events[0].envelope["metadata"];
    assert_eq!(metadata["team_id"], team_id.to_string());
    assert_eq!(metadata["member_id"], member_id.as_ref());
    assert_eq!(metadata["removed_by"], member_id.as_ref());
    assert_eq!(metadata["role"], "admin");
}

#[tokio::test]
async fn test_remove_user_from_team_rolls_back_remove_when_customer_decrement_fails() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.removed_member = Some(TeamMember {
        team_id,
        user_id: member_id.clone().into_owned(),
        role: TeamRole::Member,
        plan: SeatPlan::Premium,
    });
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let rollback_remove_calls = team_repo.rollback_remove_calls.clone();
    team_repo.removed_member_crm_access = false;
    let rolled_back_crm_access = team_repo.rolled_back_crm_access.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        fail_decrement: true,
        ..Default::default()
    };
    let decrement_calls = customer_repo.decrement_calls.clone();
    let channels_repo = RecordingChannelService::default();
    let remove_channel_calls = channels_repo.leave_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let remove_role_calls = roles_service.remove_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        channels_repo,
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let err = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .err()
        .unwrap();

    assert!(matches!(err, RemoveUserFromTeamError::CustomerError(_)));
    assert_eq!(
        *decrement_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert_eq!(*rollback_remove_calls.lock().unwrap(), 1);
    assert_eq!(*rolled_back_crm_access.lock().unwrap(), vec![false]);
    assert!(remove_channel_calls.lock().unwrap().is_empty());
    assert!(remove_role_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_join_team_rolls_back_customer_roles_and_accept_when_channel_add_fails() {
    let team_id = uuid::Uuid::from_u128(1);
    let invite_id = uuid::Uuid::from_u128(2);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let rollback_accept_calls = team_repo.rollback_accept_calls.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        ..Default::default()
    };
    let increment_calls = customer_repo.increment_calls.clone();
    let decrement_calls = customer_repo.decrement_calls.clone();
    let channels_repo = RecordingChannelService {
        fail_auto_join: true,
        ..Default::default()
    };
    let roles_service = MockUserRolesAndPermissionsService::default();
    let upsert_role_calls = roles_service.upsert_calls.clone();
    let remove_role_calls = roles_service.remove_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        channels_repo,
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let err = service.join_team(&invite_id, &user_id).await.err().unwrap();

    assert!(matches!(err, JoinTeamError::TeamError(_)));
    assert_eq!(
        *increment_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert_eq!(
        *decrement_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert_eq!(*rollback_accept_calls.lock().unwrap(), 1);
    assert_eq!(upsert_role_calls.lock().unwrap().len(), 1);
    assert_eq!(remove_role_calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn team_analytics_join_team_does_not_emit_when_join_is_rolled_back() {
    let team_id = uuid::Uuid::from_u128(323);
    let invite_id = uuid::Uuid::from_u128(324);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let customer_repo = MockCustomerRepository {
        subscription_id,
        ..Default::default()
    };
    let channels_repo = RecordingChannelService {
        fail_auto_join: true,
        ..Default::default()
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let service = build_service_with_analytics(
        team_repo,
        customer_repo,
        channels_repo,
        MockUserRolesAndPermissionsService::default(),
        MockTeamAnalytics::new(events.clone()),
    );

    let err = service.join_team(&invite_id, &user_id).await.err().unwrap();

    assert!(matches!(err, JoinTeamError::TeamError(_)));
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_remove_user_from_team_rolls_back_customer_and_remove_when_channel_remove_fails() {
    let team_id = uuid::Uuid::from_u128(1);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.removed_member = Some(TeamMember {
        team_id,
        user_id: member_id.clone().into_owned(),
        role: TeamRole::Member,
        plan: SeatPlan::Premium,
    });
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let rollback_remove_calls = team_repo.rollback_remove_calls.clone();
    team_repo.removed_member_crm_access = false;
    let rolled_back_crm_access = team_repo.rolled_back_crm_access.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        ..Default::default()
    };
    let increment_calls = customer_repo.increment_calls.clone();
    let decrement_calls = customer_repo.decrement_calls.clone();
    let channels_repo = RecordingChannelService {
        fail_leave: true,
        ..Default::default()
    };
    let roles_service = MockUserRolesAndPermissionsService::default();
    let remove_role_calls = roles_service.remove_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        channels_repo,
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let err = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .err()
        .unwrap();

    assert!(matches!(err, RemoveUserFromTeamError::TeamError(_)));
    assert_eq!(
        *decrement_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert_eq!(
        *increment_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert_eq!(*rollback_remove_calls.lock().unwrap(), 1);
    assert_eq!(*rolled_back_crm_access.lock().unwrap(), vec![false]);
    assert!(remove_role_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn team_analytics_remove_user_from_team_does_not_emit_when_remove_is_rolled_back() {
    let team_id = uuid::Uuid::from_u128(332);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.removed_member = Some(TeamMember {
        team_id,
        user_id: member_id.clone().into_owned(),
        role: TeamRole::Member,
        plan: SeatPlan::Premium,
    });
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let customer_repo = MockCustomerRepository {
        subscription_id,
        ..Default::default()
    };
    let channels_repo = RecordingChannelService {
        fail_leave: true,
        ..Default::default()
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let service = build_service_with_analytics(
        team_repo,
        customer_repo,
        channels_repo,
        MockUserRolesAndPermissionsService::default(),
        MockTeamAnalytics::new(events.clone()),
    );

    let err = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .err()
        .unwrap();

    assert!(matches!(err, RemoveUserFromTeamError::TeamError(_)));
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_try_join_team_by_domain_no_matching_team_returns_none() {
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);

    let customer_repo = MockCustomerRepository::default();
    let increment_calls = customer_repo.increment_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let member = service.try_join_team_by_domain(&user_id).await.unwrap();

    assert!(member.is_none());
    assert!(increment_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_try_join_team_by_domain_adds_member_directly() {
    let team_id = uuid::Uuid::from_u128(77);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.team_id_for_domain = Some(team_id);
    team_repo.add_user_to_team_result = Some(make_team_member(
        team_id,
        "macro|member@example.com",
        TeamRole::Member,
    ));
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let remove_user_calls = team_repo.remove_user_calls.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        ..Default::default()
    };
    let increment_calls = customer_repo.increment_calls.clone();
    let decrement_calls = customer_repo.decrement_calls.clone();

    let channels_repo = RecordingChannelService::default();
    let add_channel_calls = channels_repo.auto_join_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let upsert_role_calls = roles_service.upsert_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        channels_repo,
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let member = service
        .try_join_team_by_domain(&user_id)
        .await
        .unwrap()
        .expect("user should have been auto-joined");

    assert_eq!(member.team_id, team_id);
    assert_eq!(member.user_id.as_ref(), user_id.as_ref());
    assert_eq!(member.role, TeamRole::Member);
    assert_eq!(
        *increment_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert!(decrement_calls.lock().unwrap().is_empty());
    assert_eq!(
        *add_channel_calls.lock().unwrap(),
        vec![(team_id, user_id.as_ref().to_string())]
    );
    assert_eq!(upsert_role_calls.lock().unwrap().len(), 1);
    assert_eq!(*remove_user_calls.lock().unwrap(), 0);
}

#[tokio::test]
async fn test_try_join_team_by_domain_returns_none_when_already_member() {
    let team_id = uuid::Uuid::from_u128(78);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    // add_user_to_team returns None: the user is already on the team.
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.team_id_for_domain = Some(team_id);
    team_repo.add_user_to_team_result = None;

    let customer_repo = MockCustomerRepository::default();
    let increment_calls = customer_repo.increment_calls.clone();

    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker.clone());

    let member = service.try_join_team_by_domain(&user_id).await.unwrap();

    assert!(member.is_none());
    assert!(increment_calls.lock().unwrap().is_empty());
    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn test_try_join_team_by_domain_paid_team_joins_past_former_plan_limit() {
    let team_id = uuid::Uuid::from_u128(79);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.team_id_for_domain = Some(team_id);
    team_repo.add_user_to_team_result = Some(make_team_member(
        team_id,
        "macro|member@example.com",
        TeamRole::Member,
    ));
    team_repo.team_plan = Some(TeamPlan::Idea);
    team_repo.seat_count = FORMER_IDEA_MEMBER_LIMIT;
    team_repo.team_subscription_id = Some("sub_test".parse().unwrap());

    let customer_repo = MockCustomerRepository::default();
    let increment_calls = customer_repo.increment_calls.clone();

    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker.clone());

    let member = service.try_join_team_by_domain(&user_id).await.unwrap();

    assert_eq!(member.unwrap().team_id, team_id);
    assert_eq!(
        *increment_calls.lock().unwrap(),
        vec![("sub_test".to_string(), 1)]
    );
    let events = event_broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.member_joined");
    assert_eq!(
        events[0].envelope["metadata"]["join_method"]["type"],
        "domain_auto_join"
    );
}

#[tokio::test]
async fn test_try_join_team_by_domain_rolls_back_membership_when_roles_fail() {
    let team_id = uuid::Uuid::from_u128(80);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    let mark_sent_calls: Arc<Mutex<Vec<Vec<uuid::Uuid>>>> = Arc::new(Mutex::new(Vec::new()));

    let member = make_team_member(team_id, "macro|member@example.com", TeamRole::Member);
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", mark_sent_calls);
    team_repo.team_id_for_domain = Some(team_id);
    team_repo.add_user_to_team_result = Some(member.clone());
    // The rollback removes the freshly added member again.
    team_repo.removed_member = Some(member);
    team_repo.team_subscription_id = Some(subscription_id.clone());
    let remove_user_calls = team_repo.remove_user_calls.clone();

    let customer_repo = MockCustomerRepository {
        subscription_id: subscription_id.clone(),
        ..Default::default()
    };
    let increment_calls = customer_repo.increment_calls.clone();
    let decrement_calls = customer_repo.decrement_calls.clone();

    let roles_service = MockUserRolesAndPermissionsService {
        fail_upsert: true,
        ..Default::default()
    };

    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        roles_service,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker.clone());

    let err = service
        .try_join_team_by_domain(&user_id)
        .await
        .err()
        .unwrap();

    assert!(matches!(
        err,
        JoinTeamDirectlyError::JoinTeamError(JoinTeamError::AddRolesToUserError(_))
    ));
    // The seat increment happened, was rolled back, and the membership
    // itself was removed again.
    assert_eq!(
        *increment_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert_eq!(
        *decrement_calls.lock().unwrap(),
        vec![(subscription_id.to_string(), 1)]
    );
    assert_eq!(*remove_user_calls.lock().unwrap(), 1);
    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn try_join_team_by_domain_rolls_back_membership_when_billing_lookup_fails() {
    let team_id = uuid::Uuid::from_u128(86);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();

    for (fail_payment_status, fail_subscription_id, expected_subscription_lookups) in
        [(true, false, 0), (false, true, 1)]
    {
        let mut team_repository = make_enterprise_domain_join_team_repository(team_id, &user_id);
        team_repository.enterprise = false;
        team_repository.fail_team_payment_status_lookup = fail_payment_status;
        team_repository.fail_team_subscription_id_lookup = fail_subscription_id;

        let service = TeamServiceImpl::new(
            team_repository.clone(),
            MockCustomerRepository::default(),
            RecordingChannelService::default(),
            MockUserRolesAndPermissionsService::default(),
            Arc::new(MockNotificationIngress::new(HashSet::new())),
            NoOpCrmEnqueuer,
            NoOpTeamCrmSettingsRepository,
        );

        let error = service.try_join_team_by_domain(&user_id).await.unwrap_err();

        assert!(matches!(
            error,
            JoinTeamDirectlyError::JoinTeamError(JoinTeamError::TeamError(
                TeamError::StorageLayerError(_)
            ))
        ));
        assert_eq!(*team_repository.add_user_to_team_calls.lock().unwrap(), 1);
        assert_eq!(*team_repository.remove_user_calls.lock().unwrap(), 1);
        assert_eq!(
            *team_repository
                .team_payment_status_lookup_calls
                .lock()
                .unwrap(),
            1
        );
        assert_eq!(
            *team_repository
                .team_subscription_id_lookup_calls
                .lock()
                .unwrap(),
            expected_subscription_lookups
        );
    }
}

#[tokio::test]
async fn try_join_team_by_domain_enterprise_bypasses_billing_and_preserves_side_effects() {
    let team_id = uuid::Uuid::from_u128(81);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository = make_enterprise_domain_join_team_repository(team_id, &user_id);
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    )
    .with_event_broker(event_broker.clone());

    let member = service
        .try_join_team_by_domain(&user_id)
        .await
        .unwrap()
        .expect("enterprise user should have been auto-joined");

    assert_eq!(member.team_id, team_id);
    assert_eq!(member.user_id, user_id);
    assert_eq!(member.role, TeamRole::Member);
    assert_eq!(
        *team_repository
            .enterprise_status_lookup_calls
            .lock()
            .unwrap(),
        1
    );
    assert_eq!(*team_repository.add_user_to_team_calls.lock().unwrap(), 1);
    assert_eq!(*team_repository.remove_user_calls.lock().unwrap(), 0);
    assert_no_enterprise_join_team_billing_calls(&team_repository, &customer_repository);
    assert_eq!(
        *roles_service.upsert_calls.lock().unwrap(),
        vec![(
            user_id.as_ref().to_string(),
            vec![RoleId::TeamSubscriber, RoleId::SubOpus]
        )]
    );
    assert!(roles_service.remove_calls.lock().unwrap().is_empty());
    assert_eq!(
        *channels_repository.auto_join_calls.lock().unwrap(),
        vec![(team_id, user_id.as_ref().to_string())]
    );
    assert!(channels_repository.leave_calls.lock().unwrap().is_empty());
    assert_eq!(
        *crm_enqueuer.populated.lock().unwrap(),
        vec![user_id.as_ref().to_string()]
    );
    assert!(events.lock().unwrap().is_empty());
    let published_events = event_broker.events();
    assert_eq!(published_events.len(), 1);
    assert_eq!(
        published_events[0].envelope["event_type"],
        "team.member_joined"
    );
    let metadata = &published_events[0].envelope["metadata"];
    assert_eq!(metadata["team_id"], team_id.to_string());
    assert_eq!(metadata["member_id"], user_id.as_ref());
    assert_eq!(metadata["teammate_ids"], serde_json::json!([]));
    assert_eq!(metadata["role"], "member");
    assert_eq!(metadata["join_method"]["type"], "domain_auto_join");
}

#[tokio::test]
async fn try_join_team_by_domain_enterprise_joins_past_former_plan_limit() {
    let team_id = uuid::Uuid::from_u128(82);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mut team_repository = make_enterprise_domain_join_team_repository(team_id, &user_id);
    team_repository.team_plan = Some(TeamPlan::Idea);
    team_repository.seat_count = FORMER_IDEA_MEMBER_LIMIT;
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    );

    let member = service.try_join_team_by_domain(&user_id).await.unwrap();

    assert_eq!(member.unwrap().team_id, team_id);
    assert_eq!(
        *team_repository
            .enterprise_status_lookup_calls
            .lock()
            .unwrap(),
        1
    );
    assert_eq!(*team_repository.add_user_to_team_calls.lock().unwrap(), 1);
    assert_eq!(*team_repository.remove_user_calls.lock().unwrap(), 0);
    assert_no_enterprise_join_team_billing_calls(&team_repository, &customer_repository);
    assert_eq!(roles_service.upsert_calls.lock().unwrap().len(), 1);
    assert_eq!(
        *channels_repository.auto_join_calls.lock().unwrap(),
        vec![(team_id, user_id.as_ref().to_string())]
    );
    assert_eq!(
        *crm_enqueuer.populated.lock().unwrap(),
        vec![user_id.as_ref().to_string()]
    );
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn try_join_team_by_domain_enterprise_rolls_back_membership_when_roles_fail() {
    let team_id = uuid::Uuid::from_u128(83);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository = make_enterprise_domain_join_team_repository(team_id, &user_id);
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService {
        fail_upsert: true,
        ..Default::default()
    };
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    );

    let error = service.try_join_team_by_domain(&user_id).await.unwrap_err();

    assert!(matches!(
        error,
        JoinTeamDirectlyError::JoinTeamError(JoinTeamError::AddRolesToUserError(_))
    ));
    assert_eq!(*team_repository.add_user_to_team_calls.lock().unwrap(), 1);
    assert_eq!(*team_repository.remove_user_calls.lock().unwrap(), 1);
    assert_no_enterprise_join_team_billing_calls(&team_repository, &customer_repository);
    assert_eq!(roles_service.upsert_calls.lock().unwrap().len(), 1);
    assert!(roles_service.remove_calls.lock().unwrap().is_empty());
    assert!(
        channels_repository
            .auto_join_calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(crm_enqueuer.populated.lock().unwrap().is_empty());
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn try_join_team_by_domain_enterprise_rolls_back_roles_when_channels_fail() {
    let team_id = uuid::Uuid::from_u128(84);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository = make_enterprise_domain_join_team_repository(team_id, &user_id);
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService {
        fail_auto_join: true,
        ..Default::default()
    };
    let roles_service = MockUserRolesAndPermissionsService::default();
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    );

    let error = service.try_join_team_by_domain(&user_id).await.unwrap_err();

    assert!(matches!(
        error,
        JoinTeamDirectlyError::JoinTeamError(JoinTeamError::TeamError(_))
    ));
    assert_eq!(*team_repository.add_user_to_team_calls.lock().unwrap(), 1);
    assert_eq!(*team_repository.remove_user_calls.lock().unwrap(), 1);
    assert_no_enterprise_join_team_billing_calls(&team_repository, &customer_repository);
    assert_eq!(roles_service.upsert_calls.lock().unwrap().len(), 1);
    assert_eq!(roles_service.remove_calls.lock().unwrap().len(), 1);
    assert_eq!(
        *channels_repository.auto_join_calls.lock().unwrap(),
        vec![(team_id, user_id.as_ref().to_string())]
    );
    assert!(crm_enqueuer.populated.lock().unwrap().is_empty());
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn remove_user_from_team_enterprise_bypasses_billing_and_preserves_side_effects() {
    let team_id = uuid::Uuid::from_u128(91);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository =
        make_enterprise_remove_user_repository(team_id, &member_id, TeamRole::Admin);
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    )
    .with_event_broker(event_broker.clone());

    service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap();

    assert_eq!(
        *team_repository
            .enterprise_status_lookup_calls
            .lock()
            .unwrap(),
        1
    );
    assert_eq!(*team_repository.remove_user_calls.lock().unwrap(), 1);
    assert_eq!(*team_repository.rollback_remove_calls.lock().unwrap(), 0);
    assert_no_enterprise_remove_user_billing_calls(&team_repository, &customer_repository, 1);
    assert_eq!(
        *channels_repository.leave_calls.lock().unwrap(),
        vec![(team_id, member_id.as_ref().to_string())]
    );
    assert!(
        channels_repository
            .auto_join_calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        *roles_service.remove_calls.lock().unwrap(),
        vec![(
            member_id.as_ref().to_string(),
            vec![
                RoleId::TeamSubscriber,
                RoleId::SubOpus,
                RoleId::SubBusiness,
                RoleId::SubMax
            ]
        )]
    );
    assert_eq!(
        *crm_enqueuer.depopulated.lock().unwrap(),
        vec![(team_id, member_id.as_ref().to_string())]
    );
    assert_eq!(
        *events.lock().unwrap(),
        vec![TeamAnalyticsEvent::TeamLeft {
            team_id,
            member_id: member_id.clone().into_owned(),
            removed_by_id: owner_id.clone().into_owned(),
            role: TeamRole::Admin,
        }]
    );
    let published_events = event_broker.events();
    assert_eq!(published_events.len(), 1);
    assert_eq!(
        published_events[0].envelope["event_type"],
        "team.member_removed"
    );
    let metadata = &published_events[0].envelope["metadata"];
    assert_eq!(metadata["member_id"], member_id.as_ref());
    assert_eq!(metadata["removed_by"], owner_id.as_ref());
    assert_eq!(metadata["role"], "admin");
}

#[tokio::test]
async fn remove_user_from_team_enterprise_rolls_back_membership_when_channel_removal_fails() {
    let team_id = uuid::Uuid::from_u128(92);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository =
        make_enterprise_remove_user_repository(team_id, &member_id, TeamRole::Member);
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService {
        fail_leave: true,
        ..Default::default()
    };
    let roles_service = MockUserRolesAndPermissionsService::default();
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    )
    .with_event_broker(event_broker.clone());

    let error = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap_err();

    assert!(matches!(error, RemoveUserFromTeamError::TeamError(_)));
    assert!(event_broker.events().is_empty());
    assert_eq!(*team_repository.remove_user_calls.lock().unwrap(), 1);
    assert_eq!(*team_repository.rollback_remove_calls.lock().unwrap(), 1);
    assert_no_enterprise_remove_user_billing_calls(&team_repository, &customer_repository, 0);
    assert_eq!(
        *channels_repository.leave_calls.lock().unwrap(),
        vec![(team_id, member_id.as_ref().to_string())]
    );
    assert!(
        channels_repository
            .auto_join_calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(roles_service.remove_calls.lock().unwrap().is_empty());
    assert!(crm_enqueuer.depopulated.lock().unwrap().is_empty());
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn remove_user_from_team_enterprise_rolls_back_membership_and_channels_when_role_removal_fails()
 {
    let team_id = uuid::Uuid::from_u128(93);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repository =
        make_enterprise_remove_user_repository(team_id, &member_id, TeamRole::Member);
    let customer_repository = MockCustomerRepository::default();
    let left_channel_ids = vec![uuid::Uuid::from_u128(9301), uuid::Uuid::from_u128(9302)];
    let channels_repository = RecordingChannelService {
        leave_channel_ids: left_channel_ids.clone(),
        fail_restore: true,
        ..Default::default()
    };
    let roles_service = MockUserRolesAndPermissionsService {
        fail_remove: true,
        ..Default::default()
    };
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    );

    let error = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        RemoveUserFromTeamError::RemoveRolesFromUserError(_)
    ));
    assert_eq!(*team_repository.remove_user_calls.lock().unwrap(), 1);
    assert_eq!(*team_repository.rollback_remove_calls.lock().unwrap(), 1);
    assert_no_enterprise_remove_user_billing_calls(&team_repository, &customer_repository, 0);
    assert_eq!(
        *channels_repository.leave_calls.lock().unwrap(),
        vec![(team_id, member_id.as_ref().to_string())]
    );
    assert!(
        channels_repository
            .auto_join_calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        *channels_repository.restore_calls.lock().unwrap(),
        vec![(member_id.as_ref().to_string(), left_channel_ids)]
    );
    assert_eq!(roles_service.remove_calls.lock().unwrap().len(), 1);
    assert!(crm_enqueuer.depopulated.lock().unwrap().is_empty());
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn remove_user_from_team_enterprise_status_read_precedes_membership_removal() {
    let team_id = uuid::Uuid::from_u128(94);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mut team_repository =
        make_enterprise_remove_user_repository(team_id, &member_id, TeamRole::Member);
    team_repository.fail_enterprise_status_lookup = true;
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    );

    let error = service
        .remove_user_from_team(
            test_team_receipt::<AdminTeamRole>(team_id, &owner_id),
            &member_id,
        )
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        RemoveUserFromTeamError::TeamError(TeamError::StorageLayerError(_))
    ));
    assert_eq!(
        *team_repository
            .enterprise_status_lookup_calls
            .lock()
            .unwrap(),
        1
    );
    assert_eq!(*team_repository.remove_user_calls.lock().unwrap(), 0);
    assert_eq!(*team_repository.rollback_remove_calls.lock().unwrap(), 0);
    assert_no_enterprise_remove_user_billing_calls(&team_repository, &customer_repository, 0);
    assert!(channels_repository.leave_calls.lock().unwrap().is_empty());
    assert!(
        channels_repository
            .auto_join_calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(roles_service.remove_calls.lock().unwrap().is_empty());
    assert!(crm_enqueuer.depopulated.lock().unwrap().is_empty());
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn team_contacts_invite_join_enqueues_distinct_owner_and_member_edges() {
    let team_id = uuid::Uuid::from_u128(6001);
    let invite_id = uuid::Uuid::from_u128(6002);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let user_id = MacroUserIdStr::parse_from_str("macro|joining@example.com").unwrap();
    let first_teammate = "macro|first@example.com";
    let second_teammate = "macro|second@example.com";
    let team = Team::new(
        team_id,
        "Contacts Team".to_string(),
        "contacts-team".to_string(),
        owner_id.clone().into_owned(),
        false,
        true,
    );
    let team_repository = make_enterprise_join_team_repository(team_id, invite_id, &user_id)
        .with_team(team)
        .with_team_members(vec![
            make_team_member(team_id, owner_id.as_ref(), TeamRole::Owner),
            make_team_member(team_id, first_teammate, TeamRole::Member),
            make_team_member(team_id, first_teammate, TeamRole::Admin),
            make_team_member(team_id, second_teammate, TeamRole::Member),
            make_team_member(team_id, user_id.as_ref(), TeamRole::Member),
            make_team_member(team_id, user_id.as_ref(), TeamRole::Admin),
        ]);
    let contacts_enqueuer = RecordingContactsEnqueuer::default();
    let service = TeamServiceImpl::new(
        team_repository,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_contacts_enqueuer(contacts_enqueuer.clone());

    service.join_team(&invite_id, &user_id).await.unwrap();

    let batches = contacts_enqueuer.batches.lock().unwrap();
    assert_eq!(batches.len(), 1);
    assert_eq!(batches[0].len(), 3);
    assert_eq!(
        contact_connection_set(&batches[0]),
        HashSet::from([
            (user_id.as_ref().to_string(), owner_id.as_ref().to_string()),
            (user_id.as_ref().to_string(), first_teammate.to_string()),
            (user_id.as_ref().to_string(), second_teammate.to_string()),
        ])
    );
}

#[tokio::test]
async fn team_contacts_invite_join_swallows_enqueue_failure_without_rollback() {
    let team_id = uuid::Uuid::from_u128(6003);
    let invite_id = uuid::Uuid::from_u128(6004);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let user_id = MacroUserIdStr::parse_from_str("macro|joining@example.com").unwrap();
    let team = Team::new(
        team_id,
        "Contacts Team".to_string(),
        "contacts-team".to_string(),
        owner_id.into_owned(),
        false,
        true,
    );
    let team_repository =
        make_enterprise_join_team_repository(team_id, invite_id, &user_id).with_team(team);
    let contacts_enqueuer = RecordingContactsEnqueuer::failing();
    let service = TeamServiceImpl::new(
        team_repository.clone(),
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_contacts_enqueuer(contacts_enqueuer.clone());

    let member = service.join_team(&invite_id, &user_id).await.unwrap();

    assert_eq!(member.user_id, user_id);
    assert_eq!(*team_repository.rollback_accept_calls.lock().unwrap(), 0);
    assert_eq!(contacts_enqueuer.batches.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn team_contacts_invite_join_swallows_roster_failure() {
    let team_id = uuid::Uuid::from_u128(6005);
    let invite_id = uuid::Uuid::from_u128(6006);
    let user_id = MacroUserIdStr::parse_from_str("macro|joining@example.com").unwrap();
    let team_repository = make_enterprise_join_team_repository(team_id, invite_id, &user_id);
    let contacts_enqueuer = RecordingContactsEnqueuer::default();
    let service = TeamServiceImpl::new(
        team_repository.clone(),
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_contacts_enqueuer(contacts_enqueuer.clone());

    let member = service.join_team(&invite_id, &user_id).await.unwrap();

    assert_eq!(member.user_id, user_id);
    assert_eq!(*team_repository.get_team_by_id_calls.lock().unwrap(), 1);
    assert_eq!(*team_repository.rollback_accept_calls.lock().unwrap(), 0);
    assert!(contacts_enqueuer.batches.lock().unwrap().is_empty());
}

#[tokio::test]
async fn team_contacts_invite_join_skips_empty_connection_batch() {
    let team_id = uuid::Uuid::from_u128(6007);
    let invite_id = uuid::Uuid::from_u128(6008);
    let user_id = MacroUserIdStr::parse_from_str("macro|joining@example.com").unwrap();
    let team = Team::new(
        team_id,
        "Contacts Team".to_string(),
        "contacts-team".to_string(),
        user_id.clone().into_owned(),
        false,
        true,
    );
    let team_repository =
        make_enterprise_join_team_repository(team_id, invite_id, &user_id).with_team(team);
    let contacts_enqueuer = RecordingContactsEnqueuer::default();
    let service = TeamServiceImpl::new(
        team_repository,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_contacts_enqueuer(contacts_enqueuer.clone());

    service.join_team(&invite_id, &user_id).await.unwrap();

    assert!(contacts_enqueuer.batches.lock().unwrap().is_empty());
}

#[tokio::test]
async fn team_contacts_invite_join_does_not_enqueue_when_channel_work_rolls_back() {
    let team_id = uuid::Uuid::from_u128(6009);
    let invite_id = uuid::Uuid::from_u128(6010);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let user_id = MacroUserIdStr::parse_from_str("macro|joining@example.com").unwrap();
    let team = Team::new(
        team_id,
        "Contacts Team".to_string(),
        "contacts-team".to_string(),
        owner_id.into_owned(),
        false,
        true,
    );
    let team_repository =
        make_enterprise_join_team_repository(team_id, invite_id, &user_id).with_team(team);
    let contacts_enqueuer = RecordingContactsEnqueuer::default();
    let service = TeamServiceImpl::new(
        team_repository.clone(),
        MockCustomerRepository::default(),
        RecordingChannelService {
            fail_auto_join: true,
            ..Default::default()
        },
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_contacts_enqueuer(contacts_enqueuer.clone());

    let error = service.join_team(&invite_id, &user_id).await.unwrap_err();

    assert!(matches!(error, JoinTeamError::TeamError(_)));
    assert_eq!(*team_repository.rollback_accept_calls.lock().unwrap(), 1);
    assert_eq!(*team_repository.get_team_by_id_calls.lock().unwrap(), 0);
    assert!(contacts_enqueuer.batches.lock().unwrap().is_empty());
}

#[tokio::test]
async fn team_contacts_domain_join_enqueues_distinct_owner_and_member_edges() {
    let team_id = uuid::Uuid::from_u128(6011);
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let user_id = MacroUserIdStr::parse_from_str("macro|joining@example.com").unwrap();
    let teammate_id = "macro|teammate@example.com";
    let team = Team::new(
        team_id,
        "Contacts Team".to_string(),
        "contacts-team".to_string(),
        owner_id.clone().into_owned(),
        false,
        true,
    );
    let team_repository = make_enterprise_domain_join_team_repository(team_id, &user_id)
        .with_team(team)
        .with_team_members(vec![
            make_team_member(team_id, teammate_id, TeamRole::Member),
            make_team_member(team_id, teammate_id, TeamRole::Admin),
            make_team_member(team_id, user_id.as_ref(), TeamRole::Member),
        ]);
    let contacts_enqueuer = RecordingContactsEnqueuer::default();
    let service = TeamServiceImpl::new(
        team_repository,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_contacts_enqueuer(contacts_enqueuer.clone());

    service
        .try_join_team_by_domain(&user_id)
        .await
        .unwrap()
        .expect("user should join the team");

    let batches = contacts_enqueuer.batches.lock().unwrap();
    assert_eq!(batches.len(), 1);
    assert_eq!(batches[0].len(), 2);
    assert_eq!(
        contact_connection_set(&batches[0]),
        HashSet::from([
            (user_id.as_ref().to_string(), owner_id.as_ref().to_string()),
            (user_id.as_ref().to_string(), teammate_id.to_string()),
        ])
    );
}

#[tokio::test]
async fn team_contacts_domain_join_does_not_enqueue_without_matching_team() {
    let user_id = MacroUserIdStr::parse_from_str("macro|joining@example.com").unwrap();
    let team_repository = MockTeamRepository::new(
        Vec::new(),
        "Contacts Team",
        Arc::new(Mutex::new(Vec::new())),
    );
    let contacts_enqueuer = RecordingContactsEnqueuer::default();
    let service = TeamServiceImpl::new(
        team_repository.clone(),
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_contacts_enqueuer(contacts_enqueuer.clone());

    let member = service.try_join_team_by_domain(&user_id).await.unwrap();

    assert!(member.is_none());
    assert_eq!(*team_repository.get_team_by_id_calls.lock().unwrap(), 0);
    assert!(contacts_enqueuer.batches.lock().unwrap().is_empty());
}

#[tokio::test]
async fn team_contacts_domain_join_does_not_enqueue_for_existing_member() {
    let team_id = uuid::Uuid::from_u128(6012);
    let user_id = MacroUserIdStr::parse_from_str("macro|joining@example.com").unwrap();
    let mut team_repository = MockTeamRepository::new(
        Vec::new(),
        "Contacts Team",
        Arc::new(Mutex::new(Vec::new())),
    );
    team_repository.team_id_for_domain = Some(team_id);
    team_repository.add_user_to_team_result = None;
    let contacts_enqueuer = RecordingContactsEnqueuer::default();
    let service = TeamServiceImpl::new(
        team_repository.clone(),
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_contacts_enqueuer(contacts_enqueuer.clone());

    let member = service.try_join_team_by_domain(&user_id).await.unwrap();

    assert!(member.is_none());
    assert_eq!(*team_repository.get_team_by_id_calls.lock().unwrap(), 0);
    assert!(contacts_enqueuer.batches.lock().unwrap().is_empty());
}

#[tokio::test]
async fn team_contacts_domain_join_enqueues_past_former_plan_limit() {
    let team_id = uuid::Uuid::from_u128(6013);
    let user_id = MacroUserIdStr::parse_from_str("macro|joining@example.com").unwrap();
    let mut team_repository = MockTeamRepository::new(
        Vec::new(),
        "Contacts Team",
        Arc::new(Mutex::new(Vec::new())),
    );
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    team_repository = team_repository.with_team(Team::new(
        team_id,
        "Contacts Team".to_string(),
        "CONTACTS_TEAM".to_string(),
        owner.clone().into_owned(),
        false,
        true,
    ));
    team_repository.team_id_for_domain = Some(team_id);
    team_repository.team_plan = Some(TeamPlan::Idea);
    team_repository.seat_count = FORMER_IDEA_MEMBER_LIMIT;
    team_repository.add_user_to_team_result = Some(make_team_member(
        team_id,
        user_id.as_ref(),
        TeamRole::Member,
    ));
    let contacts_enqueuer = RecordingContactsEnqueuer::default();
    let service = TeamServiceImpl::new(
        team_repository.clone(),
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_contacts_enqueuer(contacts_enqueuer.clone());

    let member = service.try_join_team_by_domain(&user_id).await.unwrap();

    assert_eq!(member.unwrap().team_id, team_id);
    assert_eq!(*team_repository.add_user_to_team_calls.lock().unwrap(), 1);
    let batches = contacts_enqueuer.batches.lock().unwrap();
    assert_eq!(batches.len(), 1);
    assert_eq!(
        contact_connection_set(&batches[0]),
        HashSet::from([(user_id.as_ref().to_string(), owner.as_ref().to_string())])
    );
}

#[tokio::test]
async fn try_join_team_by_domain_undoes_the_membership_when_the_enterprise_status_read_fails() {
    let team_id = uuid::Uuid::from_u128(85);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mut team_repository = make_enterprise_domain_join_team_repository(team_id, &user_id);
    team_repository.fail_enterprise_status_lookup = true;
    let customer_repository = MockCustomerRepository::default();
    let channels_repository = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let crm_enqueuer = RecordingCrmEnqueuer::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let service = TeamServiceImpl::new_with_analytics(
        team_repository.clone(),
        customer_repository.clone(),
        channels_repository.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        crm_enqueuer.clone(),
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    );

    let error = service.try_join_team_by_domain(&user_id).await.unwrap_err();

    assert!(matches!(
        error,
        JoinTeamDirectlyError::JoinTeamError(JoinTeamError::TeamError(
            TeamError::StorageLayerError(_)
        ))
    ));
    assert_eq!(
        *team_repository
            .enterprise_status_lookup_calls
            .lock()
            .unwrap(),
        1
    );
    // The membership is written under the billing guard, then undone.
    assert_eq!(*team_repository.add_user_to_team_calls.lock().unwrap(), 1);
    assert_eq!(*team_repository.remove_user_calls.lock().unwrap(), 1);
    assert_no_enterprise_join_team_billing_calls(&team_repository, &customer_repository);
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
    assert!(
        channels_repository
            .auto_join_calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(crm_enqueuer.populated.lock().unwrap().is_empty());
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn create_team_without_subscription_skips_convert_and_defaults_auto_join() {
    let user_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(Vec::new(), "Free Team", mark_sent_calls);
    let created_auto_join_domains = team_repo.created_auto_join_domains.clone();
    let created_team_id = *team_repo.created_team.id();

    let customer_repo = MockCustomerRepository::default();
    let convert_calls = customer_repo.convert_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let team = service
        .create_team(&user_id, "Free Team", None, true)
        .await
        .unwrap();

    assert_eq!(*team.id(), created_team_id);
    assert!(convert_calls.lock().unwrap().is_empty());
    // example.com is not a generic email domain, so the team is created with it.
    assert_eq!(
        *created_auto_join_domains.lock().unwrap(),
        vec![Some("example.com".to_owned())]
    );
}

#[tokio::test]
async fn create_team_with_subscription_converts_and_defaults_auto_join() {
    let user_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(Vec::new(), "Paid Team", mark_sent_calls);
    let created_auto_join_domains = team_repo.created_auto_join_domains.clone();

    let customer_repo = MockCustomerRepository::default();
    let convert_calls = customer_repo.convert_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let subscription_id: stripe::SubscriptionId = "sub_test".parse().unwrap();
    service
        .create_team(&user_id, "Paid Team", Some(&subscription_id), true)
        .await
        .unwrap();

    assert_eq!(convert_calls.lock().unwrap().len(), 1);
    assert_eq!(
        *created_auto_join_domains.lock().unwrap(),
        vec![Some("example.com".to_owned())]
    );
}

#[tokio::test]
async fn create_team_generic_domain_does_not_default_auto_join() {
    let user_id = MacroUserIdStr::parse_from_str("macro|owner@gmail.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(Vec::new(), "Personal Team", mark_sent_calls);
    let created_auto_join_domains = team_repo.created_auto_join_domains.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    service
        .create_team(&user_id, "Personal Team", None, true)
        .await
        .unwrap();

    assert_eq!(*created_auto_join_domains.lock().unwrap(), vec![None]);
}

#[tokio::test]
async fn create_team_without_domain_join_leaves_auto_join_off() {
    let user_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let team_repo = MockTeamRepository::new(Vec::new(), "Closed Team", mark_sent_calls);
    let created_auto_join_domains = team_repo.created_auto_join_domains.clone();
    let auto_join_toggle_calls = team_repo.auto_join_toggle_calls.clone();

    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    service
        .create_team(&user_id, "Closed Team", None, false)
        .await
        .unwrap();

    assert_eq!(*created_auto_join_domains.lock().unwrap(), vec![None]);
    assert!(auto_join_toggle_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn invite_users_to_team_free_team_under_cap_skips_billing() {
    let team_id = uuid::Uuid::from_u128(7000);
    let invite_id = uuid::Uuid::from_u128(7001);
    let invited_by = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(
        vec![make_invite("member@example.com", invite_id, team_id)],
        "Free Team",
        mark_sent_calls.clone(),
    );
    // A free team: in good standing, no subscription linked.
    team_repo.team_payment_status = true;
    team_repo.team_subscription_id = None;
    team_repo.seat_count = FORMER_FREE_MEMBER_LIMIT - 1;

    let invitation_persistence_calls = team_repo.invite_users_to_team_calls.clone();

    let customer_repo = MockCustomerRepository::default();
    let customer_subscription_lookup_calls = customer_repo.subscription_lookup_calls.clone();
    let increment_calls = customer_repo.increment_calls.clone();

    let notification_ingress = Arc::new(MockNotificationIngress::new(HashSet::new()));
    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        notification_ingress.clone(),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let invite_emails = vec![
        Email::parse_from_str("member@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invite_emails.as_slice()).unwrap();
    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);

    let result = service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap();

    assert_eq!(result.len(), 1);
    assert_eq!(*invitation_persistence_calls.lock().unwrap(), 1);
    assert_eq!(*customer_subscription_lookup_calls.lock().unwrap(), 0);
    assert!(increment_calls.lock().unwrap().is_empty());
    assert_eq!(*mark_sent_calls.lock().unwrap(), vec![vec![invite_id]]);
}

#[tokio::test]
async fn invite_users_to_team_free_team_allows_invites_past_former_limit() {
    let team_id = uuid::Uuid::from_u128(7010);
    let invite_id = uuid::Uuid::from_u128(7011);
    let invited_by = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(
        vec![make_invite("member@example.com", invite_id, team_id)],
        "Free Team",
        mark_sent_calls,
    );
    team_repo.team_payment_status = true;
    team_repo.team_subscription_id = None;
    team_repo.seat_count = FORMER_FREE_MEMBER_LIMIT;

    let invitation_persistence_calls = team_repo.invite_users_to_team_calls.clone();

    let customer_repo = MockCustomerRepository::default();
    let increment_calls = customer_repo.increment_calls.clone();
    let convert_calls = customer_repo.convert_calls.clone();
    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let invite_emails = vec![
        Email::parse_from_str("member@example.com")
            .unwrap()
            .lowercase(),
    ];
    let invites = non_empty::NonEmpty::new(invite_emails.as_slice()).unwrap();
    let receipt = test_team_receipt::<MemberTeamRole>(team_id, &invited_by);

    let result = service
        .invite_users_to_team(receipt, invites, false)
        .await
        .unwrap();

    assert_eq!(result.len(), 1);
    assert_eq!(*invitation_persistence_calls.lock().unwrap(), 1);
    assert!(increment_calls.lock().unwrap().is_empty());
    assert!(convert_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn join_team_free_team_skips_billing_and_premium_roles() {
    let team_id = uuid::Uuid::from_u128(7020);
    let invite_id = uuid::Uuid::from_u128(7021);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Free Team", mark_sent_calls);
    team_repo.team_payment_status = true;
    team_repo.team_subscription_id = None;
    // Seat count already includes the newly accepted member.
    team_repo.seat_count = FORMER_FREE_MEMBER_LIMIT;
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    let rollback_accept_calls = team_repo.rollback_accept_calls.clone();

    let customer_repo = MockCustomerRepository::default();
    let increment_calls = customer_repo.increment_calls.clone();
    let channels_repo = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let events = Arc::new(Mutex::new(Vec::new()));

    let service = TeamServiceImpl::new_with_analytics(
        team_repo,
        customer_repo,
        channels_repo.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
        MockTeamAnalytics::new(events.clone()),
    );

    let member = service.join_team(&invite_id, &user_id).await.unwrap();

    assert_eq!(member.team_id, team_id);
    assert_eq!(*rollback_accept_calls.lock().unwrap(), 0);
    assert!(increment_calls.lock().unwrap().is_empty());
    // Free teams do not grant premium roles.
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
    assert_eq!(
        *channels_repo.auto_join_calls.lock().unwrap(),
        vec![(team_id, user_id.as_ref().to_string())]
    );
    assert_eq!(events.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn join_team_free_team_accepts_sixth_member_without_billing_or_premium_roles() {
    let team_id = uuid::Uuid::from_u128(7030);
    let invite_id = uuid::Uuid::from_u128(7031);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Free Team", mark_sent_calls);
    team_repo.team_payment_status = true;
    team_repo.team_subscription_id = None;
    team_repo.seat_count = FORMER_FREE_MEMBER_LIMIT + 1;
    team_repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &user_id));
    let rollback_accept_calls = team_repo.rollback_accept_calls.clone();

    let customer_repo = MockCustomerRepository::default();
    let increment_calls = customer_repo.increment_calls.clone();
    let channels_repo = RecordingChannelService::default();
    let roles_service = MockUserRolesAndPermissionsService::default();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        channels_repo.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let member = service.join_team(&invite_id, &user_id).await.unwrap();

    assert_eq!(member.team_id, team_id);
    assert_eq!(*rollback_accept_calls.lock().unwrap(), 0);
    assert!(increment_calls.lock().unwrap().is_empty());
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
    assert_eq!(
        *channels_repo.auto_join_calls.lock().unwrap(),
        vec![(team_id, user_id.as_ref().to_string())]
    );
}

#[tokio::test]
async fn try_join_team_by_domain_free_team_adds_sixth_member_without_billing_or_premium_roles() {
    let team_id = uuid::Uuid::from_u128(7040);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let mark_sent_calls = Arc::new(Mutex::new(Vec::new()));
    let member = TeamMember {
        team_id,
        user_id: user_id.clone().into_owned(),
        role: TeamRole::Member,
        plan: SeatPlan::Premium,
    };
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Free Team", mark_sent_calls);
    team_repo.team_id_for_domain = Some(team_id);
    team_repo.team_payment_status = true;
    team_repo.team_subscription_id = None;
    team_repo.seat_count = FORMER_FREE_MEMBER_LIMIT + 1;
    team_repo.add_user_to_team_result = Some(member.clone());
    team_repo.removed_member = Some(member);
    let add_user_calls = team_repo.add_user_to_team_calls.clone();
    let remove_user_calls = team_repo.remove_user_calls.clone();

    let customer_repo = MockCustomerRepository::default();
    let increment_calls = customer_repo.increment_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();
    let channels = RecordingChannelService::default();
    let event_broker = RecordingEventBroker::default();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        channels.clone(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker.clone());

    let result = service.try_join_team_by_domain(&user_id).await.unwrap();

    assert_eq!(result.unwrap().team_id, team_id);
    assert_eq!(*add_user_calls.lock().unwrap(), 1);
    assert_eq!(*remove_user_calls.lock().unwrap(), 0);
    assert!(increment_calls.lock().unwrap().is_empty());
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
    assert_eq!(
        *channels.auto_join_calls.lock().unwrap(),
        vec![(team_id, user_id.as_ref().to_string())]
    );
    let events = event_broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].envelope["event_type"], "team.member_joined");
    assert_eq!(
        events[0].envelope["metadata"]["join_method"]["type"],
        "domain_auto_join"
    );
}

/// A domain auto-join into a legacy team (no team subscription, not marked
/// paying) whose owner has a Stripe customer, so joining backfills.
fn legacy_team_domain_join(
    team_id: uuid::Uuid,
    user_id: &MacroUserIdStr<'_>,
) -> MockTeamRepository {
    let owner_id = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let member = TeamMember {
        team_id,
        user_id: user_id.clone().into_owned(),
        role: TeamRole::Member,
        plan: SeatPlan::Premium,
    };
    let mut team_repo =
        MockTeamRepository::new(Vec::new(), "Legacy Team", Arc::new(Mutex::new(Vec::new())))
            .with_team(Team::new(
                team_id,
                "Legacy Team".to_string(),
                "legacy-team".to_string(),
                owner_id.into_owned(),
                false,
                false,
            ));
    team_repo.team_id_for_domain = Some(team_id);
    team_repo.team_payment_status = false;
    team_repo.team_subscription_id = None;
    team_repo.stripe_customer_id = Some("cus_backfill_domain".parse().unwrap());
    team_repo.add_user_to_team_result = Some(member.clone());
    team_repo.removed_member = Some(member);
    team_repo
}

#[tokio::test]
async fn try_join_team_by_domain_legacy_team_without_owner_subscription_joins_free() {
    let team_id = uuid::Uuid::from_u128(7050);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repo = legacy_team_domain_join(team_id, &user_id);
    let remove_user_calls = team_repo.remove_user_calls.clone();

    let customer_repo = MockCustomerRepository {
        no_active_subscription: true,
        ..Default::default()
    };
    let subscription_lookup_calls = customer_repo.subscription_lookup_calls.clone();
    let increment_calls = customer_repo.increment_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let result = service.try_join_team_by_domain(&user_id).await.unwrap();

    assert_eq!(result.unwrap().team_id, team_id);
    assert_eq!(*subscription_lookup_calls.lock().unwrap(), 1);
    assert_eq!(*remove_user_calls.lock().unwrap(), 0);
    assert!(increment_calls.lock().unwrap().is_empty());
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn try_join_team_by_domain_rolls_back_when_the_subscription_lookup_fails() {
    let team_id = uuid::Uuid::from_u128(7060);
    let user_id = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    let team_repo = legacy_team_domain_join(team_id, &user_id);
    let remove_user_calls = team_repo.remove_user_calls.clone();

    let customer_repo = MockCustomerRepository {
        fail_subscription_lookup: true,
        ..Default::default()
    };
    let increment_calls = customer_repo.increment_calls.clone();
    let roles_service = MockUserRolesAndPermissionsService::default();

    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo,
        RecordingChannelService::default(),
        roles_service.clone(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let err = service
        .try_join_team_by_domain(&user_id)
        .await
        .err()
        .unwrap();

    assert!(matches!(
        err,
        JoinTeamDirectlyError::JoinTeamError(JoinTeamError::CustomerError(
            CustomerError::StorageLayerError(_)
        ))
    ));
    assert_eq!(*remove_user_calls.lock().unwrap(), 1);
    assert!(increment_calls.lock().unwrap().is_empty());
    assert!(roles_service.upsert_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn invite_join_does_not_create_teammate_dms_inline() {
    let team_id = uuid::Uuid::from_u128(7100);
    let invite_id = uuid::Uuid::from_u128(7101);
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let joiner = MacroUserIdStr::parse_from_str("macro|joiner@example.com").unwrap();
    let teammate = MacroUserIdStr::parse_from_str("macro|teammate@example.com").unwrap();
    let team = Team::new(
        team_id,
        "DM Team".to_string(),
        "DM_TEAM".to_string(),
        owner.clone().into_owned(),
        false,
        true,
    );
    let team_repository = make_enterprise_join_team_repository(team_id, invite_id, &joiner)
        .with_team(team)
        .with_team_members(vec![
            make_team_member(team_id, owner.as_ref(), TeamRole::Owner),
            make_team_member(team_id, teammate.as_ref(), TeamRole::Member),
            make_team_member(team_id, teammate.as_ref(), TeamRole::Admin),
            make_team_member(team_id, joiner.as_ref(), TeamRole::Member),
        ]);
    let channels = RecordingChannelService::default();
    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new(
        team_repository,
        MockCustomerRepository::default(),
        channels.clone(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker.clone());

    service.join_team(&invite_id, &joiner).await.unwrap();

    assert!(channels.ensure_dms_calls.lock().unwrap().is_empty());
    let events = event_broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].envelope["metadata"]["teammate_ids"],
        serde_json::json!([owner.as_ref(), teammate.as_ref()])
    );
}

#[tokio::test]
async fn domain_join_does_not_create_teammate_dms_inline() {
    let team_id = uuid::Uuid::from_u128(7110);
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let joiner = MacroUserIdStr::parse_from_str("macro|joiner@example.com").unwrap();
    let teammate = MacroUserIdStr::parse_from_str("macro|teammate@example.com").unwrap();
    let team = Team::new(
        team_id,
        "DM Team".to_string(),
        "DM_TEAM".to_string(),
        owner.clone().into_owned(),
        false,
        true,
    );
    let team_repository = make_enterprise_domain_join_team_repository(team_id, &joiner)
        .with_team(team)
        .with_team_members(vec![
            make_team_member(team_id, teammate.as_ref(), TeamRole::Member),
            make_team_member(team_id, teammate.as_ref(), TeamRole::Admin),
            make_team_member(team_id, joiner.as_ref(), TeamRole::Member),
        ]);
    let channels = RecordingChannelService::default();
    let event_broker = RecordingEventBroker::default();
    let service = TeamServiceImpl::new(
        team_repository,
        MockCustomerRepository::default(),
        channels.clone(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_event_broker(event_broker.clone());

    service
        .try_join_team_by_domain(&joiner)
        .await
        .unwrap()
        .unwrap();

    assert!(channels.ensure_dms_calls.lock().unwrap().is_empty());
    let events = event_broker.events();
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].envelope["metadata"]["teammate_ids"],
        serde_json::json!([owner.as_ref(), teammate.as_ref()])
    );
}

#[tokio::test]
async fn failed_upgrade_usage_reset_rolls_back_the_team_seat_and_roles() {
    let team_id = uuid::Uuid::from_u128(5109);
    let admin_id = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    let member_id = "macro|member@example.com";
    let mut team_repo = MockTeamRepository::new(Vec::new(), "Test Team", Default::default())
        .with_team_members(vec![make_team_member(team_id, member_id, TeamRole::Member)]);
    team_repo.team_subscription_id = Some("sub_team".parse().unwrap());
    let plan_calls = team_repo.patch_team_member_plan_calls.clone();
    let customer_repo = MockCustomerRepository::default();
    let move_calls = customer_repo.move_seat_calls.clone();
    let roles = MockUserRolesAndPermissionsService::default();
    let upsert_calls = roles.upsert_calls.clone();
    let service = build_member_plan_service(team_repo, customer_repo, roles)
        .with_open_seat_release(RecordingOpenSeatRelease::failing());
    let error = service
        .set_team_member_plan(
            test_team_receipt::<AdminTeamRole>(team_id, &admin_id),
            &MacroUserIdStr::parse_from_str(member_id).unwrap(),
            SeatPlan::Max,
        )
        .await
        .unwrap_err();
    assert!(matches!(error, SetTeamMemberPlanError::UsageReset(_)));
    assert_eq!(
        *plan_calls.lock().unwrap(),
        vec![
            (team_id, member_id.to_string(), SeatPlan::Max),
            (team_id, member_id.to_string(), SeatPlan::Premium),
        ]
    );
    assert_eq!(
        *move_calls.lock().unwrap(),
        vec![
            ("sub_team".to_string(), SeatPlan::Premium, SeatPlan::Max),
            ("sub_team".to_string(), SeatPlan::Max, SeatPlan::Premium),
        ]
    );
    assert_eq!(
        upsert_calls.lock().unwrap().last().unwrap().1,
        vec![RoleId::TeamSubscriber, RoleId::SubOpus]
    );
}

#[tokio::test]
async fn renewed_downgrades_update_membership_and_roles_without_resetting_usage() {
    let team_id = uuid::Uuid::from_u128(5400);
    let member = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, "macro|max@example.com", TeamRole::Member)
    };
    let mut team = MockTeamRepository::new(Vec::new(), "Renewal", Default::default())
        .with_team_members(vec![member]);
    team.team_subscription_id = Some("sub_team".parse().unwrap());
    let writes = team.patch_team_member_plan_calls.clone();
    let customer = MockCustomerRepository {
        renewed_plans: vec![("macro|max@example.com".into(), SeatPlan::Premium)],
        ..Default::default()
    };
    let ack = customer.acknowledged.clone();
    let roles = MockUserRolesAndPermissionsService::default();
    let upserts = roles.upsert_calls.clone();
    let billing = RecordingOpenSeatRelease::default();
    let service =
        build_member_plan_service(team, customer, roles).with_open_seat_release(billing.clone());
    service
        .restore_permissions_for_team_members(&team_id, None)
        .await
        .unwrap();
    assert_eq!(
        *writes.lock().unwrap(),
        vec![(
            team_id,
            "macro|max@example.com".to_string(),
            SeatPlan::Premium
        )]
    );
    assert!(upserts.lock().unwrap()[0].1.contains(&RoleId::SubOpus));
    assert!(!upserts.lock().unwrap()[0].1.contains(&RoleId::SubMax));
    assert!(billing.plan_changes.lock().unwrap().is_empty());
    assert_eq!(*ack.lock().unwrap(), 1);
}

#[tokio::test]
async fn concurrent_renewal_cannot_overwrite_a_completed_max_upgrade() {
    let team_id = uuid::Uuid::from_u128(5401);
    let user = MacroUserIdStr::try_from("macro|max@example.com").unwrap();
    let admin = MacroUserIdStr::try_from("macro|admin@example.com").unwrap();
    let member = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, user.as_ref(), TeamRole::Member)
    };
    let mut team = MockTeamRepository::new(Vec::new(), "Renewal", Default::default())
        .with_team_members(vec![member]);
    team.team_subscription_id = Some("sub_team".parse().unwrap());
    let writes = team.patch_team_member_plan_calls.clone();
    let read = Arc::new(tokio::sync::Notify::new());
    let resume = Arc::new(tokio::sync::Notify::new());
    let customer = MockCustomerRepository {
        renewed_plans: vec![(user.to_string(), SeatPlan::Premium)],
        renewal_read_pause: Some((read.clone(), resume.clone())),
        ..Default::default()
    };
    let moves = customer.move_seat_calls.clone();
    let roles = MockUserRolesAndPermissionsService::default();
    let upserts = roles.upsert_calls.clone();
    let service = build_member_plan_service(team, customer, roles);
    let webhook_service = service.clone();
    let webhook = tokio::spawn(async move {
        webhook_service
            .restore_permissions_for_team_members(&team_id, None)
            .await
    });
    read.notified().await;
    let upgrade_service = service.clone();
    let mut upgrade = tokio::spawn(async move {
        upgrade_service
            .set_team_member_plan(
                test_team_receipt::<AdminTeamRole>(team_id, &admin),
                &user,
                SeatPlan::Max,
            )
            .await
    });
    // The provider facts already read by the webhook must be applied before
    // another instance can reconcile them and perform a newer seat upgrade.
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(40), &mut upgrade)
            .await
            .is_err()
    );
    assert!(writes.lock().unwrap().is_empty());
    resume.notify_one();
    webhook.await.unwrap().unwrap();
    let upgraded = tokio::time::timeout(std::time::Duration::from_secs(2), upgrade)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(upgraded.plan, SeatPlan::Max);
    assert_eq!(writes.lock().unwrap().last().unwrap().2, SeatPlan::Max);
    assert_eq!(moves.lock().unwrap().last().unwrap().1, SeatPlan::Premium);
    assert_eq!(moves.lock().unwrap().last().unwrap().2, SeatPlan::Max);
    assert!(
        upserts
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .1
            .contains(&RoleId::SubMax)
    );
    service
        .restore_permissions_for_team_members(&team_id, None)
        .await
        .unwrap();
    assert_eq!(writes.lock().unwrap().last().unwrap().2, SeatPlan::Max);
    assert!(
        upserts
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .1
            .contains(&RoleId::SubMax)
    );
}

#[tokio::test]
async fn removal_before_renewal_webhook_decrements_the_effective_pro_seat() {
    let team_id = uuid::Uuid::from_u128(5402);
    let user = MacroUserIdStr::try_from("macro|max@example.com").unwrap();
    let admin = MacroUserIdStr::try_from("macro|admin@example.com").unwrap();
    let member = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, user.as_ref(), TeamRole::Member)
    };
    let retained = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, "macro|retained@example.com", TeamRole::Member)
    };
    let unchanged = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, "macro|unchanged@example.com", TeamRole::Member)
    };
    let mut team = MockTeamRepository::new(Vec::new(), "Renewal", Default::default())
        .with_team_members(vec![member.clone(), retained.clone(), unchanged]);
    team.removed_member = Some(member);
    team.team_subscription_id = Some("sub_team".parse().unwrap());
    let customer = MockCustomerRepository {
        renewed_plans: vec![
            (user.to_string(), SeatPlan::Premium),
            (retained.user_id.to_string(), SeatPlan::Premium),
        ],
        ..Default::default()
    };
    let seat_changes = customer.seat_plan_calls.clone();
    let acknowledged = customer.acknowledged.clone();
    let roles = MockUserRolesAndPermissionsService {
        roles: Arc::new(Mutex::new(HashSet::from([
            RoleId::TeamSubscriber,
            RoleId::SubMax,
        ]))),
        ..Default::default()
    };
    let upserts = roles.upsert_calls.clone();
    let removals = roles.remove_calls.clone();
    let service = build_member_plan_service(team, customer, roles);
    service
        .remove_user_from_team(test_team_receipt::<AdminTeamRole>(team_id, &admin), &user)
        .await
        .unwrap();
    assert_eq!(
        *seat_changes.lock().unwrap(),
        vec![("sub_team".into(), SeatPlan::Premium, 1)]
    );
    assert_eq!(*acknowledged.lock().unwrap(), 1);
    assert_eq!(
        *upserts.lock().unwrap(),
        vec![
            (user.to_string(), vec![RoleId::SubOpus]),
            (retained.user_id.to_string(), vec![RoleId::SubOpus]),
        ]
    );
    assert!(removals.lock().unwrap().iter().any(|(user, roles)| {
        user == retained.user_id.as_ref() && roles.contains(&RoleId::SubMax)
    }));
}

#[tokio::test]
async fn unpaid_member_removal_reconciles_renewed_seats_without_restoring_paid_access() {
    let team_id = uuid::Uuid::from_u128(5404);
    let user = MacroUserIdStr::try_from("macro|max@example.com").unwrap();
    let admin = MacroUserIdStr::try_from("macro|admin@example.com").unwrap();
    let member = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, user.as_ref(), TeamRole::Member)
    };
    let retained = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, "macro|retained@example.com", TeamRole::Member)
    };
    let mut team = MockTeamRepository::new(Vec::new(), "Unpaid renewal", Default::default())
        .with_team_members(vec![member.clone(), retained.clone()]);
    team.removed_member = Some(member);
    team.team_subscription_id = Some("sub_team".parse().unwrap());
    team.team_payment_status = false;
    let writes = team.patch_team_member_plan_calls.clone();
    let customer = MockCustomerRepository {
        renewed_plans: vec![
            (user.to_string(), SeatPlan::Premium),
            (retained.user_id.to_string(), SeatPlan::Premium),
        ],
        ..Default::default()
    };
    let seat_changes = customer.seat_plan_calls.clone();
    let acknowledged = customer.acknowledged.clone();
    // Failed renewal has already revoked paid roles from every team member.
    let roles = MockUserRolesAndPermissionsService {
        fail_upsert: true,
        ..Default::default()
    };
    let upserts = roles.upsert_calls.clone();
    let service = build_member_plan_service(team, customer, roles);
    service
        .remove_user_from_team(test_team_receipt::<AdminTeamRole>(team_id, &admin), &user)
        .await
        .unwrap();
    assert_eq!(
        *writes.lock().unwrap(),
        vec![
            (team_id, user.to_string(), SeatPlan::Premium),
            (team_id, retained.user_id.to_string(), SeatPlan::Premium),
        ]
    );
    assert_eq!(
        *seat_changes.lock().unwrap(),
        vec![("sub_team".into(), SeatPlan::Premium, 1)]
    );
    assert!(upserts.lock().unwrap().is_empty());
    assert_eq!(*acknowledged.lock().unwrap(), 1);
}

#[tokio::test]
async fn failed_renewal_revocation_waits_for_member_removal_reconciliation() {
    let team_id = uuid::Uuid::from_u128(5405);
    let user = MacroUserIdStr::try_from("macro|max@example.com").unwrap();
    let admin = MacroUserIdStr::try_from("macro|admin@example.com").unwrap();
    let member = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, user.as_ref(), TeamRole::Member)
    };
    let retained = TeamMember {
        plan: SeatPlan::Max,
        ..make_team_member(team_id, "macro|retained@example.com", TeamRole::Member)
    };
    let mut team = MockTeamRepository::new(Vec::new(), "Renewal", Default::default())
        .with_team_members(vec![member.clone(), retained.clone()]);
    team.removed_member = Some(member);
    team.team_subscription_id = Some("sub_team".parse().unwrap());
    let read = Arc::new(tokio::sync::Notify::new());
    let resume = Arc::new(tokio::sync::Notify::new());
    let customer = MockCustomerRepository {
        renewed_plans: vec![(retained.user_id.to_string(), SeatPlan::Premium)],
        renewal_read_pause: Some((read.clone(), resume.clone())),
        ..Default::default()
    };
    let roles = MockUserRolesAndPermissionsService {
        roles: Arc::new(Mutex::new(HashSet::from([
            RoleId::TeamSubscriber,
            RoleId::SubMax,
        ]))),
        ..Default::default()
    };
    let upserts = roles.upsert_calls.clone();
    let removals = roles.remove_calls.clone();
    let service = build_member_plan_service(team, customer, roles);
    let removal_service = service.clone();
    let removal = tokio::spawn(async move {
        removal_service
            .remove_user_from_team(test_team_receipt::<AdminTeamRole>(team_id, &admin), &user)
            .await
    });
    read.notified().await;
    let revoke_service = service.clone();
    let mut revoke = tokio::spawn(async move {
        revoke_service
            .revoke_permissions_for_team_members(&team_id)
            .await
    });
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(40), &mut revoke)
            .await
            .is_err()
    );
    assert!(removals.lock().unwrap().is_empty());
    resume.notify_one();
    removal.await.unwrap().unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(2), revoke)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(
        *upserts.lock().unwrap(),
        vec![(retained.user_id.to_string(), vec![RoleId::SubOpus])]
    );
    let removals = removals.lock().unwrap();
    let (_, roles) = removals
        .iter()
        .rfind(|(user, _)| user == retained.user_id.as_ref())
        .unwrap();
    assert!(roles.contains(&RoleId::TeamSubscriber));
    assert!(roles.contains(&RoleId::SubOpus));
}

#[tokio::test]
async fn member_plan_reconciliation_preserves_revocation_when_payment_status_lags() {
    for requested in [SeatPlan::Max, SeatPlan::Premium] {
        let team_id = uuid::Uuid::from_u128(5406);
        let user = MacroUserIdStr::try_from("macro|max@example.com").unwrap();
        let admin = MacroUserIdStr::try_from("macro|admin@example.com").unwrap();
        let member = TeamMember {
            plan: SeatPlan::Max,
            ..make_team_member(team_id, user.as_ref(), TeamRole::Member)
        };
        let mut team = MockTeamRepository::new(Vec::new(), "Unpaid renewal", Default::default())
            .with_team_members(vec![member]);
        team.team_subscription_id = Some("sub_team".parse().unwrap());
        // The failure webhook revoked roles but has not yet stamped paying=false.
        team.team_payment_status = true;
        let customer = MockCustomerRepository {
            renewed_plans: vec![(user.to_string(), SeatPlan::Premium)],
            fail_move_seat: true,
            ..Default::default()
        };
        let roles = MockUserRolesAndPermissionsService {
            fail_upsert: true,
            ..Default::default()
        };
        let upserts = roles.upsert_calls.clone();
        let service = build_member_plan_service(team, customer, roles);
        let result = service
            .set_team_member_plan(
                test_team_receipt::<AdminTeamRole>(team_id, &admin),
                &user,
                requested,
            )
            .await;
        if requested == SeatPlan::Max {
            assert!(matches!(
                result,
                Err(SetTeamMemberPlanError::CustomerError(_))
            ));
        } else {
            assert_eq!(result.unwrap().plan, SeatPlan::Premium);
        }
        assert!(upserts.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn failed_renewal_marks_nonpaying_before_releasing_plan_change_guard() {
    let team_id = uuid::Uuid::from_u128(5407);
    let user = MacroUserIdStr::try_from("macro|pro@example.com").unwrap();
    let admin = MacroUserIdStr::try_from("macro|admin@example.com").unwrap();
    let member = make_team_member(team_id, user.as_ref(), TeamRole::Member);
    let mut team = MockTeamRepository::new(Vec::new(), "Renewal", Default::default())
        .with_team_members(vec![member]);
    team.team_subscription_id = Some("sub_team".parse().unwrap());
    team.team_payment_status = true;
    let payment_updates = team.payment_update_calls.clone();
    // A successful provider mock proves paying=false itself blocks the upgrade.
    let customer = MockCustomerRepository::default();
    let moves = customer.move_seat_calls.clone();
    let entered = Arc::new(tokio::sync::Notify::new());
    let resume = Arc::new(tokio::sync::Notify::new());
    let roles = MockUserRolesAndPermissionsService {
        roles: Arc::new(Mutex::new(HashSet::from([
            RoleId::TeamSubscriber,
            RoleId::SubOpus,
        ]))),
        role_removal_pause: Some((entered.clone(), resume.clone())),
        ..Default::default()
    };
    let upserts = roles.upsert_calls.clone();
    let service = build_member_plan_service(team, customer, roles);
    let revoke_service = service.clone();
    let revoke = tokio::spawn(async move {
        revoke_service
            .revoke_permissions_for_team_members(&team_id)
            .await
    });
    entered.notified().await;
    assert_eq!(*payment_updates.lock().unwrap(), vec![(team_id, false)]);
    let upgrade_service = service.clone();
    let mut upgrade = tokio::spawn(async move {
        upgrade_service
            .set_team_member_plan(
                test_team_receipt::<AdminTeamRole>(team_id, &admin),
                &user,
                SeatPlan::Max,
            )
            .await
    });
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(40), &mut upgrade)
            .await
            .is_err()
    );
    assert!(moves.lock().unwrap().is_empty());
    assert!(upserts.lock().unwrap().is_empty());
    // Release the member's removal, then the owner's personal role removal.
    resume.notify_one();
    resume.notify_one();
    revoke.await.unwrap().unwrap();
    let result = tokio::time::timeout(std::time::Duration::from_secs(2), upgrade)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(result, Err(SetTeamMemberPlanError::TeamNotPaying)));
    assert!(moves.lock().unwrap().is_empty());
    assert!(upserts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn failed_member_removal_preserves_the_pending_downgrade() {
    #[derive(Clone, Copy, Debug)]
    enum Failure {
        Decrement,
        Channels,
        Roles,
        Release,
    }
    for failure in [
        Failure::Decrement,
        Failure::Channels,
        Failure::Roles,
        Failure::Release,
    ] {
        let team_id = uuid::Uuid::from_u128(5403);
        let user = MacroUserIdStr::try_from("macro|max@example.com").unwrap();
        let admin = MacroUserIdStr::try_from("macro|admin@example.com").unwrap();
        let member = TeamMember {
            plan: SeatPlan::Max,
            ..make_team_member(team_id, user.as_ref(), TeamRole::Member)
        };
        let mut team = MockTeamRepository::new(Vec::new(), "Pending", Default::default());
        team.removed_member = Some(member);
        team.team_subscription_id = Some("sub_team".parse().unwrap());
        let restored = team.rollback_remove_calls.clone();
        let customer = MockCustomerRepository {
            pending_plan: Some(SeatPlan::Premium),
            fail_decrement: matches!(failure, Failure::Decrement),
            ..Default::default()
        };
        let changes = customer.schedule_calls.clone();
        let channels = RecordingChannelService {
            fail_leave: matches!(failure, Failure::Channels),
            ..Default::default()
        };
        let roles = MockUserRolesAndPermissionsService {
            fail_remove: matches!(failure, Failure::Roles),
            ..Default::default()
        };
        let billing = RecordingOpenSeatRelease {
            fail: matches!(failure, Failure::Release),
            ..Default::default()
        };
        let service = TeamServiceImpl::new(
            team,
            customer.clone(),
            channels,
            roles,
            Arc::new(MockNotificationIngress::new(HashSet::new())),
            NoOpCrmEnqueuer,
            NoOpTeamCrmSettingsRepository,
        )
        .with_open_seat_release(billing);
        assert!(
            service
                .remove_user_from_team(test_team_receipt::<AdminTeamRole>(team_id, &admin), &user)
                .await
                .is_err(),
            "{failure:?}"
        );
        assert_eq!(*restored.lock().unwrap(), 1, "{failure:?}");
        assert_eq!(
            changes.lock().unwrap().first().unwrap().2,
            None,
            "{failure:?}"
        );
        let pending = customer
            .pending_seat_plan(&"sub_team".parse().unwrap(), &user)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(pending.plan, SeatPlan::Premium, "{failure:?}");
    }
}

// -- Invite reminders --

fn due_reminder(invite: u128, reminder_number: u8) -> DueInviteReminder {
    DueInviteReminder {
        team_invite_id: uuid::Uuid::from_u128(invite),
        team_id: uuid::Uuid::from_u128(8000),
        team_name: "Acme".to_string(),
        email: format!("invitee{invite}@example.com"),
        invited_by: "macro|owner@example.com".to_string(),
        reminder_number,
        enterprise: false,
        paying: true,
        has_subscription: true,
        is_agent: false,
    }
}

fn build_reminder_service(
    due: Vec<DueInviteReminder>,
    fail_indices: HashSet<usize>,
) -> (impl InviteReminderSender, Arc<MockNotificationIngress>) {
    let team_repo = MockTeamRepository::new(Vec::new(), "Acme", Arc::new(Mutex::new(Vec::new())));
    *team_repo.due_invite_reminders.lock().unwrap() = due;
    let notification_ingress = Arc::new(MockNotificationIngress::new(fail_indices));
    let service = TeamServiceImpl::new(
        team_repo,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        notification_ingress.clone(),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );
    (service, notification_ingress)
}

/// Each claimed invite gets one reminder email, marked as a reminder and
/// written by the original inviter, with no in-app notification.
#[tokio::test]
async fn invite_reminders_email_each_claimed_invite() {
    let (service, notification_ingress) =
        build_reminder_service(vec![due_reminder(1, 1), due_reminder(2, 2)], HashSet::new());

    let report = service.send_due_invite_reminders().await.unwrap();

    assert_eq!(
        report,
        InviteReminderReport {
            claimed: 2,
            sent: 2,
            failed: 0
        }
    );
    let requests = notification_ingress.recorded_requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for (request, invite) in requests.iter().zip([1u128, 2]) {
        let content = &request["req"]["notification"]["content"];
        assert_eq!(content["reminder"], true);
        assert_eq!(content["teamName"], "Acme");
        assert_eq!(content["inviterName"], "Olivia Owner");
        assert_eq!(
            content["teamInviteId"],
            uuid::Uuid::from_u128(invite).to_string()
        );
        assert_eq!(request["req"]["sender_id"], "macro|owner@example.com");
        assert_eq!(
            request["req"]["recipient_ids"],
            serde_json::json!([format!("macro|invitee{invite}@example.com")])
        );
        assert!(!request["build_email"].is_null());
        assert_eq!(request["send_conn_gateway"], false);
    }
}

/// Redelivering the same reminder reuses its notification id, while the
/// next reminder for that invite gets a new one.
#[tokio::test]
async fn invite_reminder_notification_ids_are_stable_per_reminder() {
    let (service, notification_ingress) = build_reminder_service(
        vec![due_reminder(1, 1), due_reminder(1, 1), due_reminder(1, 2)],
        HashSet::new(),
    );

    service.send_due_invite_reminders().await.unwrap();

    let ids: Vec<_> = notification_ingress
        .recorded_requests
        .lock()
        .unwrap()
        .iter()
        .map(|request| request["uuid_to_write"].clone())
        .collect();
    assert_eq!(ids[0], ids[1]);
    assert_ne!(ids[0], ids[2]);
}

/// A failed send is counted and does not stop the rest of the batch.
#[tokio::test]
async fn invite_reminders_keep_going_after_a_failed_send() {
    let (service, notification_ingress) = build_reminder_service(
        vec![due_reminder(1, 1), due_reminder(2, 1), due_reminder(3, 1)],
        HashSet::from([1]),
    );

    let report = service.send_due_invite_reminders().await.unwrap();

    assert_eq!(
        report,
        InviteReminderReport {
            claimed: 3,
            sent: 2,
            failed: 1
        }
    );
    assert_eq!(
        notification_ingress.recorded_requests.lock().unwrap().len(),
        3
    );
}

/// A sweep with nothing due sends nothing.
#[tokio::test]
async fn invite_reminders_with_nothing_due_send_nothing() {
    let (service, notification_ingress) = build_reminder_service(Vec::new(), HashSet::new());

    let report = service.send_due_invite_reminders().await.unwrap();

    assert_eq!(report, InviteReminderReport::default());
    assert!(
        notification_ingress
            .recorded_requests
            .lock()
            .unwrap()
            .is_empty()
    );
}

/// The reminder promises Pro only when joining grants it, like the invite.
#[tokio::test]
async fn invite_reminders_promise_what_joining_grants() {
    let cases = [
        // (enterprise, paying, has_subscription, plan)
        (true, false, false, "premium"),
        (false, true, true, "premium"),
        (false, true, false, "free"),
        (false, false, false, "free"),
    ];
    let due = cases
        .iter()
        .zip(1u128..)
        .map(
            |(&(enterprise, paying, has_subscription, _), invite)| DueInviteReminder {
                enterprise,
                paying,
                has_subscription,
                ..due_reminder(invite, 1)
            },
        )
        .collect();
    let (service, notification_ingress) = build_reminder_service(due, HashSet::new());

    service.send_due_invite_reminders().await.unwrap();

    let expected: Vec<_> = cases.iter().map(|case| serde_json::json!(case.3)).collect();
    assert_eq!(invitee_plans_sent(&notification_ingress), expected);
}

#[tokio::test]
async fn subscription_item_changes_go_to_the_team_subscription() {
    let mut team_repo = MockTeamRepository::new(vec![], "Team", Arc::new(Mutex::new(Vec::new())));
    team_repo.team_subscription_id = Some("sub_team".parse().unwrap());
    let customer_repo = MockCustomerRepository::default();
    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo.clone(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );
    let change = ItemQuantityChange {
        price_id: stripe::PriceId::from_str("price_computer").unwrap(),
        delta: 1,
    };

    service
        .change_team_subscription_items(
            &uuid::Uuid::nil(),
            vec![change.clone()],
            crate::domain::model::ItemProration::InvoiceNow,
            "purchase-1",
        )
        .await
        .unwrap();

    assert_eq!(
        *customer_repo.item_change_calls.lock().unwrap(),
        vec![(
            "sub_team".to_string(),
            vec![change],
            "purchase-1".to_string()
        )]
    );
}

#[tokio::test]
async fn subscription_item_changes_need_a_team_subscription() {
    let team_repo = MockTeamRepository::new(vec![], "Team", Arc::new(Mutex::new(Vec::new())));
    let customer_repo = MockCustomerRepository::default();
    let service = TeamServiceImpl::new(
        team_repo,
        customer_repo.clone(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    );

    let result = service
        .change_team_subscription_items(
            &uuid::Uuid::nil(),
            vec![ItemQuantityChange {
                price_id: stripe::PriceId::from_str("price_computer").unwrap(),
                delta: 1,
            }],
            crate::domain::model::ItemProration::InvoiceNow,
            "purchase-1",
        )
        .await;

    assert!(matches!(
        result,
        Err(TeamSubscriptionItemsError::NoSubscription)
    ));
    assert!(customer_repo.item_change_calls.lock().unwrap().is_empty());
}

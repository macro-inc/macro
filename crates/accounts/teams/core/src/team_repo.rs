//! Contains the domain logic for teams

use std::collections::HashSet;

use entity_access_core::models::{
    AdminTeamRole, EntityAccessReceipt, MemberTeamRole, OwnerTeamRole,
};
use macro_user_id::{email::Email, lowercased::Lowercase, user_id::MacroUserIdStr};
use team_id::TeamId;

use crate::join_notification::TeamJoinNotification;
use crate::model::{
    AcceptedTeamInvite, AddedTeamMember, CreateTeamError, DeleteTeamError, DueInviteReminder,
    InviteUsersToTeamError, JoinTeamByInviteLinkError, JoinTeamByInviteLinkOutcome,
    JoinTeamDirectlyError, JoinTeamError, ManageTeamInviteLinkError, PatchTeamCrmSettingsResponse,
    PatchTeamRequest, RemoveTeamInviteError, RemoveUserFromAllTeamsError, RemoveUserFromTeamError,
    RemovedTeamMember, RestorePermissionsForTeamMembersError, RevokePermissionsForTeamMembersError,
    SeatPlan, SetTeamMemberPlanError, Team, TeamError, TeamInvite, TeamInviteDetails,
    TeamInviteLinkTeam, TeamInviteLinkToken, TeamMember, TeamMembers, TeamPlan, TeamRole,
    TeamWithMembers, ToggleAutoJoinDomainError, UserTeamSeat,
};
use crate::owned_entity_cleanup::ClearedTeam;

/// The TeamRepository defines a set of actions to perform on teams data
pub trait TeamRepository<Provider: stripe_provider::StripeTypes>:
    Clone + Send + Sync + 'static
{
    /// Persist an admission notification before crossing the personal-plan boundary.
    fn record_member_join(
        &self,
        notification: &TeamJoinNotification,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// True only while this specific join still owns the membership.
    fn is_pending_admission(
        &self,
        team_id: uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
        admission_id: uuid::Uuid,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// Make the notification eligible after the personal-plan step succeeds.
    fn confirm_member_join(
        &self,
        notification_id: uuid::Uuid,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Discard a staged notification on the synchronous rollback path.
    fn abandon_member_join(
        &self,
        notification_id: uuid::Uuid,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Whether the user's membership on the team is an included seat, one the
    /// team subscription never bills. False when the user is not a member.
    fn is_seat_included(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// Whether the user is one of the team's agent teammates (a `team_agents`
    /// row), which leave through the team agents removal, not as members.
    fn is_team_agent(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// The user's seat on a team that bills seats (enterprise, or paying with
    /// an active subscription), without loading the rest of the team's roster.
    fn get_user_billed_seat(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<UserTeamSeat>, TeamError>> + Send;

    /// Gets the stripe customer id for a user
    fn get_stripe_customer_id(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<Provider::CustomerId>, TeamError>> + Send;

    /// Checks if a user has already used a trial.
    fn has_user_trialed(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// Gets the subscription id for a team
    fn get_team_subscription_id(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Option<Provider::SubscriptionId>, TeamError>> + Send;

    /// Gets the payment status for a team
    fn get_team_payment_status(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// Returns whether the team uses enterprise billing.
    fn get_team_enterprise_status(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// Gets the owner of a team.
    ///
    /// Every team has exactly one owner.
    fn get_team_owner(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<MacroUserIdStr<'static>, TeamError>> + Send;

    /// Creates a new team with the provided normalized slug. `subscription_id` is `None` for
    /// free teams. Membership is not capped by team size. `owner_plan` is the plan the owner's
    /// own seat is already billed at. `auto_join_domain` is stored as the team's auto-join domain.
    fn create_team(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team_name: &str,
        team_slug: &str,
        subscription_id: Option<&Provider::SubscriptionId>,
        owner_plan: SeatPlan,
        auto_join_domain: Option<&str>,
    ) -> impl Future<Output = Result<Team, CreateTeamError>> + Send;

    /// Moves any user-owned GitHub App installation rows to the given team.
    fn move_github_app_installation_to_team_if_exists(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), CreateTeamError>> + Send;

    /// Invites users to a team.
    /// This will also handle the teams subscription.
    /// Returns the number of users invited.
    fn invite_users_to_team(
        &self,
        team_id: &uuid::Uuid,
        invited_by: &MacroUserIdStr<'_>,
        invites: non_empty::NonEmpty<&[Email<Lowercase<'_>>]>,
        is_agent: bool,
    ) -> impl Future<Output = Result<Vec<TeamInvite<'_>>, InviteUsersToTeamError>> + Send;

    /// Compares the list of users you are trying to invite to ones already invited
    /// to return a list of emails who will be newly invited
    fn get_new_invites(
        &self,
        team_id: &uuid::Uuid,
        invites: non_empty::NonEmpty<&[Email<Lowercase<'_>>]>,
    ) -> impl Future<Output = Result<Vec<Email<Lowercase<'static>>>, InviteUsersToTeamError>> + Send;

    /// Marks the given team invites as sent by updating their last_sent_at timestamp.
    fn mark_invites_sent(
        &self,
        invite_ids: &[uuid::Uuid],
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Claims up to `limit` unanswered invites whose next reminder is due,
    /// counting the reminder as sent. Concurrent callers claim disjoint invites.
    fn claim_due_invite_reminders(
        &self,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<DueInviteReminder>, TeamError>> + Send;

    /// Removes user from a team.
    fn remove_user_from_team(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<RemovedTeamMember<'static>, RemoveUserFromTeamError>> + Send;

    ///Gets a team invite by id
    fn get_team_invite_by_id(
        &self,
        team_invite_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<TeamInvite<'_>, TeamError>> + Send;

    /// Deletes a team invite from a team.
    fn delete_team_invite(
        &self,
        team_id: &uuid::Uuid,
        team_invite_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), RemoveTeamInviteError>> + Send;

    /// Updates a team subscription id
    fn update_team_subscription(
        &self,
        team_id: &uuid::Uuid,
        subscription_id: &Provider::SubscriptionId,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Updates the teams payment status
    fn update_team_payment_status(
        &self,
        team_id: &uuid::Uuid,
        paying: bool,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Deletes a team that owns nothing, with the access grants it and its
    /// bots were given.
    fn delete_team(
        &self,
        cleared: &ClearedTeam,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Gets all members of a team including the owner
    fn get_all_team_members(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<TeamMember<'_>>, TeamError>> + Send;

    /// Accepts a team invite for a user.
    ///
    /// Returns the accepted member and a snapshot of the invite so the operation can be rolled
    /// back if a later customer/billing side effect fails. An agent account
    /// (`"User"."isAgent"`) joins on an included seat.
    fn accept_team_invite(
        &self,
        team_invite_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<AcceptedTeamInvite<'static>, TeamError>> + Send;

    /// Rolls back a previously accepted team invite.
    fn rollback_accept_team_invite(
        &self,
        accepted_invite: &AcceptedTeamInvite<'_>,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Rolls back a previously removed team member, restoring whether its
    /// seat was included and its stored CRM preference.
    fn rollback_remove_user_from_team(
        &self,
        removed_member: &RemovedTeamMember<'_>,
        seat_included: bool,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Checks if a user is a member (not owner) of any team
    fn is_user_member_of_team(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// Gets the members of the team.
    /// This does not include the team owner.
    fn get_team_members(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<TeamMember<'_>>, TeamError>> + Send;

    /// The members a paying team bills a seat for: everyone, owner included,
    /// except members whose seat is included (agent teammates and agent accounts).
    fn get_billable_team_members(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<TeamMember<'static>>, TeamError>> + Send;

    /// Checks if a list of users are members of any team that is not in the
    /// provided list of ignore_team_ids.
    /// Returns a list of MacroUserId for all users that are members of another team.
    fn bulk_is_member_of_other_team(
        &self,
        ignore_team_ids: non_empty::NonEmpty<&[uuid::Uuid]>,
        users: non_empty::NonEmpty<&[MacroUserIdStr<'_>]>,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'_>>, TeamError>> + Send;

    /// Gets a team by id with all its members
    fn get_team_by_id(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<TeamWithMembers, TeamError>> + Send;

    /// Gets all teams for a user
    fn get_user_teams(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<Team>, TeamError>> + Send;

    /// Gets all team invites for a user (by email)
    fn get_user_team_invites(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<TeamInviteDetails>, TeamError>> + Send;

    /// Gets all invites for a team
    fn get_team_invites(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<TeamInviteDetails>, TeamError>> + Send;

    /// Gets the name of a team
    fn get_team_name(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<String, TeamError>> + Send;

    /// Gets a user's display name (first and last name). `None` when they have not set one.
    fn get_user_display_name(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<String>, TeamError>> + Send;

    /// Updates a team
    fn patch_team(
        &self,
        team_id: &uuid::Uuid,
        req: &PatchTeamRequest,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Gets the role of a user in a team
    fn get_team_role(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<TeamRole>, TeamError>> + Send;

    /// Gets the team member for the team
    fn get_team_member(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<TeamMember<'_>, TeamError>> + Send;

    /// Atomically recheck the administrator and target's current roles while
    /// changing only the target's CRM access. Refuse denying admins or owners.
    fn set_member_crm_access(
        &self,
        team_id: uuid::Uuid,
        actor: &MacroUserIdStr<'_>,
        member: &MacroUserIdStr<'_>,
        enabled: bool,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Patches the role of the provided user id for the team
    fn patch_team_user_role(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
        team_role: TeamRole,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Records the plan the provided member's seat is billed at.
    fn patch_team_member_plan(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
        plan: SeatPlan,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Get the teams current seat count
    fn get_team_seat_count(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<i32, TeamError>> + Send;

    /// Gets the teams current plan
    fn get_team_plan(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Option<TeamPlan>, TeamError>> + Send;

    /// Patches the teams current plan
    fn patch_team_plan(
        &self,
        team_id: &uuid::Uuid,
        team_plan: TeamPlan,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Toggles the team's automatic domain joining.
    ///
    /// When the team currently has no auto-join domain, sets it to the
    /// domain of the team owner's email — unless that domain is a generic
    /// email provider domain (see
    /// [`crate::model::GENERIC_EMAIL_DOMAINS`]), which is rejected.
    /// When a domain is already set, unsets it.
    ///
    /// Returns the team's auto-join domain after the toggle (None when it
    /// was unset).
    fn toggle_auto_join_domain(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Option<String>, ToggleAutoJoinDomainError>> + Send;

    /// Whether non-admin members may invite users to the team.
    fn get_team_allow_non_admin_invites(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// Flips whether non-admin members may invite users to the team.
    ///
    /// Returns the setting's value after the toggle.
    fn toggle_allow_non_admin_invites(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// Gets the id of the team whose auto-join domain matches the email
    /// domain of the provided user id, if any.
    fn get_team_id_by_domain(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, TeamError>> + Send;

    /// Adds the user directly to the team as a member without requiring an
    /// invite, removes any pending invite for that user and team, and bumps
    /// the team's seat count. Returns None when the user is already on the
    /// team.
    ///
    /// NOTE: this only touches team membership — billing, roles, and
    /// channel membership are handled by the service (see
    /// `TeamService::try_join_team_by_domain`).
    ///
    /// `seat_included` records a seat the team subscription never bills; an
    /// agent account (`"User"."isAgent"`) always joins on one.
    fn add_user_to_team(
        &self,
        team_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
        seat_included: bool,
    ) -> impl Future<Output = Result<Option<AddedTeamMember<'static>>, TeamError>> + Send;

    /// Return team ids after `after_team_id`, ordered by id, limited to `limit`.
    fn list_team_ids_after(
        &self,
        after_team_id: Option<uuid::Uuid>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<uuid::Uuid>, TeamError>> + Send;

    /// The token of the team's invite link, if the team has one.
    fn get_team_invite_link(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<Option<TeamInviteLinkToken>, TeamError>> + Send;

    /// Sets the team's invite link to `token`, replacing any existing link.
    /// `created_by` is rewarded when someone joins through it.
    fn set_team_invite_link(
        &self,
        team_id: &uuid::Uuid,
        token: &TeamInviteLinkToken,
        created_by: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Who created the invite link with `token`, if it exists and is known.
    fn get_team_invite_link_creator(
        &self,
        token: &TeamInviteLinkToken,
    ) -> impl Future<Output = Result<Option<MacroUserIdStr<'static>>, TeamError>> + Send;

    /// Removes the team's invite link. A no-op when the team has none.
    fn delete_team_invite_link(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// The team whose invite link has `token`, if any.
    fn get_team_by_invite_link(
        &self,
        token: &TeamInviteLinkToken,
    ) -> impl Future<Output = Result<Option<TeamInviteLinkTeam>, TeamError>> + Send;
}

/// The TeamMembersService defines read-only team membership queries.
pub trait TeamMembersService: Clone + Send + Sync + 'static {
    /// Lists current members and pending invites for a team.
    fn list_team_members(
        &self,
        entity_access_receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<TeamMembers, TeamError>> + Send;
}

/// The TeamService defines a set of actions to perform on the teams
pub trait TeamService<Provider: stripe_provider::StripeTypes>:
    Clone + Send + Sync + 'static
{
    /// Creates a new team. `subscription_id` is `None` for free teams.
    /// Membership is not capped by team size. With `allow_domain_join`, a team
    /// whose owner has a work email starts with the owner's domain as its
    /// auto-join domain.
    fn create_team(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team_name: &str,
        subscription_id: Option<&Provider::SubscriptionId>,
        allow_domain_join: bool,
    ) -> impl Future<Output = Result<Team, CreateTeamError>> + Send;

    /// Returns the user's active or trialing Stripe subscription id, if any.
    fn is_user_premium(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<Provider::SubscriptionId>, TeamError>> + Send;

    /// Invites users to a team
    /// This will also handle the teams subscription.
    /// Any team member may invite by default; admins can restrict
    /// inviting to admins/owners via `toggle_allow_non_admin_invites`
    /// (a non-admin caller then gets
    /// [`InviteUsersToTeamError::NonAdminInvitesDisabled`]). Removals
    /// stay admin-only.
    /// Returns the team invites created.
    fn invite_users_to_team(
        &self,
        entity_access_receipt: EntityAccessReceipt<MemberTeamRole>,
        invites: non_empty::NonEmpty<&[Email<Lowercase<'_>>]>,
        is_agent: bool,
    ) -> impl Future<Output = Result<Vec<TeamInvite<'_>>, InviteUsersToTeamError>> + Send;

    /// Remove user from a team.
    fn remove_user_from_team(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), RemoveUserFromTeamError>> + Send;

    /// Rejects an invitation to join a team.
    fn reject_invitation(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team_invite_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), RemoveTeamInviteError>> + Send;

    /// Deletes a team invite from a team.
    fn delete_team_invite(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        team_invite_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<(), RemoveTeamInviteError>> + Send;

    /// Purges everything the team and its bots own, then cancels the team
    /// subscription and deletes the team.
    fn delete_team(
        &self,
        entity_access_receipt: EntityAccessReceipt<OwnerTeamRole>,
    ) -> impl Future<Output = Result<(), DeleteTeamError>> + Send;

    /// Detaches the user from every team ahead of account deletion.
    ///
    /// A team the user owns is deleted the way [`TeamService::delete_team`]
    /// does it: the subscription is cancelled, the team and its memberships
    /// are removed, `team.deleted` is published, and members on no other
    /// team lose the team subscriber role. A team the user merely belongs to
    /// is left the way [`TeamService::remove_user_from_team`] does it, with
    /// the user recorded as the actor.
    /// NOTE: this is not exposed via axum and is meant for account deletion only.
    fn remove_user_from_all_teams(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), RemoveUserFromAllTeamsError>> + Send;

    /// Accepts a team invite for a user
    fn join_team(
        &self,
        team_invite_id: &uuid::Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<TeamMember<'_>, JoinTeamError>> + Send;

    /// Revokes team permissions for all team members, and the owner's personal
    /// Pro role unless their Stripe customer still has a live subscription.
    /// This is used when a team subscription is canceled or frozen in some way.
    /// NOTE: this is not exposed via axum and is meant for internal usage within stripe webhook only.
    fn revoke_permissions_for_team_members(
        &self,
        team_id: &TeamId,
    ) -> impl Future<Output = Result<(), RevokePermissionsForTeamMembersError>> + Send;

    /// Restores permissions for all team members.
    /// This is used when a team subscription becomes active again.
    /// NOTE: this is not exposed via axum and is meant for internal usage within stripe webhook only.
    fn restore_permissions_for_team_members(
        &self,
        team_id: &TeamId,
        started: Option<super::open_seat_release::SubscriptionStart>,
    ) -> impl Future<Output = Result<(), RestorePermissionsForTeamMembersError>> + Send;

    /// Stamps the roles of the user's team seat again, if a paying or
    /// enterprise team covers it. A personal plan's revoke removes the tier
    /// role it granted, which can be the same tier the user's team seat
    /// grants; the Stripe consumer calls this after every personal revoke so
    /// joining a team (which ends the personal plan) keeps the seat's roles.
    /// NOTE: this is not exposed via axum and is meant for internal usage within stripe webhook only.
    fn restore_member_seat_roles(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), RestorePermissionsForTeamMembersError>> + Send;

    /// Moves a member's seat to `plan`: swaps the seat between the team
    /// subscription's per-plan items (invoicing the proration now), records
    /// the plan on the membership, and re-stamps the member's tier role.
    /// Team admins and above only; the team must be paying or enterprise.
    /// Returns the member as they now stand; a no-op when already on `plan`.
    fn set_team_member_plan(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        user_id: &MacroUserIdStr<'_>,
        plan: SeatPlan,
    ) -> impl Future<Output = Result<TeamMember<'static>, SetTeamMemberPlanError>> + Send;

    /// Whether the team's seats are billed per plan through the team: a
    /// paying team with a subscription, or an enterprise team. On a free team
    /// every member pays for themself and seat plans do not apply.
    fn team_bills_per_seat(
        &self,
        team_id: &TeamId,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// How many seats the team pays for once it pays: one per member, owner
    /// included, except included seats (agent teammates and agent accounts).
    /// A free team that upgrades buys this many seats.
    fn billable_seat_count(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<u64, TeamError>> + Send;

    /// The team's current subscription id.
    /// NOTE: this is not exposed via axum and is meant for internal usage within stripe webhook only.
    fn team_subscription_id(
        &self,
        team_id: &TeamId,
    ) -> impl Future<Output = Result<Option<Provider::SubscriptionId>, TeamError>> + Send;

    /// Patches the team subscription id
    /// NOTE: this is not exposed via axum and is meant for internal usage within stripe webhook only.
    fn patch_team_subscription_id(
        &self,
        team_id: &TeamId,
        subscription_id: &Provider::SubscriptionId,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Patches the teams payment status
    /// NOTE: this is not exposed via axum and is meant for internal usage within stripe webhook only.
    fn patch_team_payment_status(
        &self,
        team_id: &TeamId,
        paying: bool,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Gets a team by id with all its members
    fn get_team(
        &self,
        entity_access_receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<TeamWithMembers, TeamError>> + Send;

    /// Gets all teams for a user
    fn get_user_teams(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<Team>, TeamError>> + Send;

    /// Gets all team invites for the authenticated user
    fn get_user_invites(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<TeamInviteDetails>, TeamError>> + Send;

    /// Gets all invites for a team
    fn get_team_invites(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
    ) -> impl Future<Output = Result<Vec<TeamInviteDetails>, TeamError>> + Send;

    /// Updates a team
    fn patch_team(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        req: &PatchTeamRequest,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Gets the team users permissions
    fn get_team_user_permissions(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<
        Output = Result<HashSet<roles_and_permissions_core::model::PermissionId>, TeamError>,
    > + Send;

    /// Legacy compatibility command. Enabling is a no-op and disabling
    /// is rejected. Records remain available; email contribution and
    /// backfill require each member's explicit CRM consent.
    fn set_team_crm_enabled(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        enabled: bool,
        backfill: bool,
    ) -> impl Future<Output = Result<PatchTeamCrmSettingsResponse, TeamError>> + Send;

    /// Toggles the team's automatic domain joining: sets the auto-join
    /// domain from the team owner's email domain when unset, removes it
    /// when set. Only team admins and above may do this.
    ///
    /// Returns the team's auto-join domain after the toggle (None when it
    /// was unset).
    fn toggle_auto_join_domain(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
    ) -> impl Future<Output = Result<Option<String>, ToggleAutoJoinDomainError>> + Send;

    /// Flips whether non-admin members may invite users to the team.
    /// Defaults to true (any member can invite); when off, only team
    /// admins and above may invite. Only team admins and above may
    /// toggle this.
    ///
    /// Returns the setting's value after the toggle.
    fn toggle_allow_non_admin_invites(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// Automatically joins the user to the team whose auto-join domain
    /// matches the user's email domain, if such a team exists. The user is
    /// added to the team directly (no invite), with the same billing /
    /// roles / channel side effects as `join_team`.
    ///
    /// Returns the new team member, or None when no team matched or the
    /// user is already on a team. Membership is not capped by plan or team size.
    fn try_join_team_by_domain(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<TeamMember<'static>>, JoinTeamDirectlyError>> + Send;

    /// Adds a team agent's account to the receipt's team with the same roles,
    /// channels, and `team.member_joined` event as any direct join. Its seat is
    /// included: the join never reads or changes the team subscription, and
    /// removing it later never decrements one.
    fn add_team_agent(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<TeamMember<'static>, JoinTeamDirectlyError>> + Send;

    /// Takes back an [`Self::add_team_agent`] membership, for when creating the
    /// agent fails after the join. Removes only the membership; deleting the
    /// account clears its roles and channels. Refuses a billed membership.
    fn undo_team_agent_join(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), RemoveUserFromTeamError>> + Send;

    /// Removes an agent teammate from the team, as [`Self::remove_user_from_team`]
    /// does a person. Only the agent teammates domain calls it: the members
    /// API refuses agents, so their computer and keys go with them.
    fn remove_team_agent(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), RemoveUserFromTeamError>> + Send;

    /// [`Self::remove_team_agent`] without an admin's receipt, for the agent
    /// teammates domain taking back an agent whose computer was released
    /// after failing its first start, or finishing a removal for an
    /// operator. `removed_by` is who invited it, or the agent itself when
    /// nobody is left to name.
    fn take_back_team_agent(
        &self,
        team_id: uuid::Uuid,
        agent_user_id: &MacroUserIdStr<'_>,
        removed_by: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), RemoveUserFromTeamError>> + Send;
}

/// Manages a team's shareable invite link and joins users through it.
///
/// Showing or creating the link is inviting, so it follows the team's invite
/// policy: any member by default, admins only when the team restricts
/// inviting. Replacing or turning off a link that already exists breaks links
/// people have shared, so only admins may do it.
pub trait TeamInviteLinkService: Clone + Send + Sync + 'static {
    /// The token of the caller's team invite link, if the team has one.
    fn get_team_invite_link(
        &self,
        entity_access_receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<Option<TeamInviteLinkToken>, ManageTeamInviteLinkError>> + Send;

    /// Creates the team's invite link, or replaces it with a new token when
    /// one already exists. Returns the new token.
    fn create_team_invite_link(
        &self,
        entity_access_receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<TeamInviteLinkToken, ManageTeamInviteLinkError>> + Send;

    /// Turns off the team's invite link.
    fn delete_team_invite_link(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// The team an invite link joins, so the user can see it before joining.
    fn get_team_by_invite_link(
        &self,
        token: &TeamInviteLinkToken,
    ) -> impl Future<Output = Result<TeamInviteLinkTeam, JoinTeamByInviteLinkError>> + Send;

    /// Adds the user to the team whose invite link has `token`, with the same
    /// billing, role, and channel side effects as accepting an email invite.
    fn join_team_by_invite_link(
        &self,
        token: &TeamInviteLinkToken,
        user_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<JoinTeamByInviteLinkOutcome, JoinTeamByInviteLinkError>> + Send;
}

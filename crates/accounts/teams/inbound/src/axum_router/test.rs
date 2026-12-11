use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    response::IntoResponse,
};
use macro_user_id::{
    cowlike::CowLike,
    email::Email,
    lowercased::Lowercase,
    user_id::{MacroUserId, MacroUserIdStr},
};
use model_user::UserContext;
use roles_and_permissions_core::model::PermissionId;
use rootcause::Report;
use serde_json::{Value, json};
use shared_entity_registry::RegisteredEntityType;
use tower::ServiceExt;
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::AdminTeamRole, entity_access_core::models::BotAccessScope,
    entity_access_core::models::BotId, entity_access_core::models::CallChannelInfo,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType, entity_access_core::models::MemberTeamRole,
    entity_access_core::models::RequiredPermission, entity_access_core::models::TeamRole,
    entity_access_core::models::UserTeamInfo, entity_access_core::ports::EntityAccessService,
};
use {
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
    macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER,
    macro_authorization_inbound::MacroAuthorizationRejection,
    macro_authorization_inbound::MacroAuthorizationState,
};

use teams_core::{
    model::{
        CreateTeamError, CustomerError, DeleteTeamError, InviteUsersToTeamError,
        JoinTeamByInviteLinkError, JoinTeamByInviteLinkOutcome, JoinTeamDirectlyError,
        JoinTeamError, ManageTeamInviteLinkError, PatchTeamCrmSettingsResponse, PatchTeamRequest,
        RemoveTeamInviteError, RemoveUserFromTeamError, RestorePermissionsForTeamMembersError,
        RevokePermissionsForTeamMembersError, SeatPlan, SetTeamMemberPlanError, Team, TeamError,
        TeamInvite, TeamInviteDetails, TeamInviteLinkTeam, TeamInviteLinkToken, TeamMember,
        TeamWithMembers, ToggleAutoJoinDomainError,
    },
    owned_entity_cleanup::OwnedEntityCleanupError,
    team_repo::{TeamInviteLinkService, TeamService},
};

use super::{
    TeamRouterState, invite_to_team::InviteToTeamError, premium_user::PremiumUserRejection,
    teams_router,
};

type SubscriptionId = <stripe_sdk_types::StripeSdk as stripe_provider::StripeTypes>::SubscriptionId;

const CUSTOMER_ERROR_SENTINEL: &str = "sentinel customer repository failure";

fn customer_error() -> CustomerError {
    CustomerError::StorageLayerError(anyhow::anyhow!(CUSTOMER_ERROR_SENTINEL))
}

trait TestHttpResponse {
    fn http_response(self) -> axum::response::Response;
}

impl TestHttpResponse for TeamError {
    fn http_response(self) -> axum::response::Response {
        super::TeamHttpError(self).into_response()
    }
}

impl TestHttpResponse for ToggleAutoJoinDomainError {
    fn http_response(self) -> axum::response::Response {
        super::TeamHttpError(self).into_response()
    }
}

impl TestHttpResponse for CreateTeamError {
    fn http_response(self) -> axum::response::Response {
        super::TeamHttpError(self).into_response()
    }
}

impl TestHttpResponse for DeleteTeamError {
    fn http_response(self) -> axum::response::Response {
        super::TeamHttpError(self).into_response()
    }
}

impl TestHttpResponse for InviteUsersToTeamError {
    fn http_response(self) -> axum::response::Response {
        super::TeamHttpError(self).into_response()
    }
}

impl TestHttpResponse for JoinTeamError {
    fn http_response(self) -> axum::response::Response {
        super::TeamHttpError(self).into_response()
    }
}

impl TestHttpResponse for RemoveTeamInviteError {
    fn http_response(self) -> axum::response::Response {
        super::TeamHttpError(self).into_response()
    }
}

impl TestHttpResponse for SetTeamMemberPlanError {
    fn http_response(self) -> axum::response::Response {
        super::TeamHttpError(self).into_response()
    }
}

impl TestHttpResponse for RemoveUserFromTeamError {
    fn http_response(self) -> axum::response::Response {
        super::TeamHttpError(self).into_response()
    }
}

impl TestHttpResponse for ManageTeamInviteLinkError {
    fn http_response(self) -> axum::response::Response {
        super::TeamHttpError(self).into_response()
    }
}

impl TestHttpResponse for JoinTeamByInviteLinkError {
    fn http_response(self) -> axum::response::Response {
        super::TeamHttpError(self).into_response()
    }
}

impl TestHttpResponse for InviteToTeamError {
    fn http_response(self) -> axum::response::Response {
        self.into_response()
    }
}

impl TestHttpResponse for PremiumUserRejection {
    fn http_response(self) -> axum::response::Response {
        self.into_response()
    }
}

impl TestHttpResponse for axum::response::Response {
    fn http_response(self) -> axum::response::Response {
        self.into_response()
    }
}

async fn response_parts(error: impl TestHttpResponse) -> (StatusCode, String, Value) {
    let response = error.http_response();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("error response body should be readable");
    let body_text = String::from_utf8(body.to_vec()).expect("error response body should be UTF-8");
    let body_json =
        serde_json::from_slice(&body).expect("error response body should contain valid JSON");

    (status, body_text, body_json)
}

async fn assert_customer_error_is_obfuscated(error: impl TestHttpResponse) {
    let (status, body_text, body_json) = response_parts(error).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body_text, r#"{"message":"internal server error"}"#);
    assert_eq!(body_json, json!({ "message": "internal server error" }));
    assert!(!body_text.contains(CUSTOMER_ERROR_SENTINEL));
}

#[tokio::test]
async fn invite_link_errors_map_to_their_statuses() {
    for (error, status) in [
        (
            ManageTeamInviteLinkError::NonAdminInvitesDisabled.http_response(),
            StatusCode::FORBIDDEN,
        ),
        (
            ManageTeamInviteLinkError::ResetRequiresAdmin.http_response(),
            StatusCode::FORBIDDEN,
        ),
        (
            JoinTeamByInviteLinkError::LinkNotFound.http_response(),
            StatusCode::NOT_FOUND,
        ),
        (
            JoinTeamByInviteLinkError::AlreadyInAnotherTeam.http_response(),
            StatusCode::CONFLICT,
        ),
        (
            JoinTeamByInviteLinkError::JoinError(JoinTeamDirectlyError::JoinTeamError(
                JoinTeamError::CustomerError(customer_error()),
            ))
            .http_response(),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ] {
        assert_eq!(error.status(), status);
    }
    assert_customer_error_is_obfuscated(JoinTeamByInviteLinkError::JoinError(
        JoinTeamDirectlyError::JoinTeamError(JoinTeamError::CustomerError(customer_error())),
    ))
    .await;
}

#[tokio::test]
async fn delete_team_customer_error_response_is_obfuscated() {
    assert_customer_error_is_obfuscated(DeleteTeamError::CustomerError(customer_error())).await;
}

#[tokio::test]
async fn delete_team_cleanup_error_says_the_team_survived_without_details() {
    let error = DeleteTeamError::OwnedEntityCleanup(OwnedEntityCleanupError::Purge {
        entity_type: RegisteredEntityType::Document,
        id: uuid::Uuid::from_u128(1),
        source: Box::new(std::io::Error::other("document storage unreachable")),
    });
    let (status, body_text, _) = response_parts(error).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        body_text,
        r#"{"message":"unable to delete the team's content; the team was not deleted"}"#
    );
}

#[tokio::test]
async fn invite_users_to_team_customer_error_response_is_obfuscated() {
    assert_customer_error_is_obfuscated(InviteUsersToTeamError::CustomerError(customer_error()))
        .await;
}

#[tokio::test]
async fn invite_to_team_customer_error_response_is_obfuscated_but_display_retains_details() {
    let error = InviteToTeamError::InviteUsersToTeamError(InviteUsersToTeamError::CustomerError(
        customer_error(),
    ));

    assert!(error.to_string().contains(CUSTOMER_ERROR_SENTINEL));
    assert_customer_error_is_obfuscated(error).await;
}

#[tokio::test]
async fn join_team_customer_error_response_is_obfuscated() {
    assert_customer_error_is_obfuscated(JoinTeamError::CustomerError(customer_error())).await;
}

#[tokio::test]
async fn remove_team_invite_customer_error_response_is_obfuscated() {
    assert_customer_error_is_obfuscated(RemoveTeamInviteError::CustomerError(customer_error()))
        .await;
}

#[tokio::test]
async fn remove_user_from_team_customer_error_response_is_obfuscated() {
    assert_customer_error_is_obfuscated(RemoveUserFromTeamError::CustomerError(customer_error()))
        .await;
}

#[tokio::test]
async fn invite_to_team_validation_error_response_is_preserved() {
    let (status, body_text, _) = response_parts(InviteToTeamError::InvalidEmails).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body_text, r#"{"message":"invalid emails detected"}"#);
}

#[tokio::test]
async fn invite_to_team_preserves_admin_only_invite_restriction() {
    let error =
        InviteToTeamError::InviteUsersToTeamError(InviteUsersToTeamError::NonAdminInvitesDisabled);
    let (status, body_text, _) = response_parts(error).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        body_text,
        r#"{"message":"only team admins may invite users to this team"}"#
    );
}

#[tokio::test]
async fn remove_team_invite_not_found_response_is_preserved() {
    let (status, body_text, _) =
        response_parts(RemoveTeamInviteError::TeamInviteDoesNotExist).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body_text, r#"{"message":"team invite does not exist"}"#);
}

#[tokio::test]
async fn remove_user_from_team_open_seat_release_error_stays_generic() {
    let error = RemoveUserFromTeamError::OpenSeatRelease(Box::new(std::io::Error::other(
        "open seat release failed",
    )));
    let (status, body_text, _) = response_parts(error).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        body_text,
        r#"{"message":"unable to remove user from team"}"#
    );
}

#[tokio::test]
async fn crm_access_rollout_refusal_is_service_unavailable() {
    let (status, _, _) = response_parts(TeamError::CrmAccessChangesUnavailable).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn a_busy_team_delete_is_retryable() {
    let (status, body_text, _) = response_parts(DeleteTeamError::TeamError(TeamError::Busy)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        body_text,
        r#"{"message":"The team is busy; try again shortly"}"#
    );
}

#[tokio::test]
async fn remove_team_owner_validation_response_is_preserved() {
    let (status, body_text, _) = response_parts(RemoveUserFromTeamError::CannotRemoveOwner).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body_text, r#"{"message":"cannot remove owner"}"#);
}

#[tokio::test]
async fn toggle_auto_join_domain_generic_domain_response_is_bad_request() {
    let (status, body_text, _) = response_parts(
        ToggleAutoJoinDomainError::GenericDomainNotAllowed("gmail.com".to_string()),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body_text,
        r#"{"message":"Auto-join isn't available for gmail.com"}"#
    );
}

#[tokio::test]
async fn toggle_auto_join_domain_storage_error_response_is_obfuscated() {
    let (status, body_text, body_json) = response_parts(ToggleAutoJoinDomainError::TeamError(
        TeamError::StorageLayerError(anyhow::anyhow!(CUSTOMER_ERROR_SENTINEL)),
    ))
    .await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body_text, r#"{"message":"internal server error"}"#);
    assert_eq!(body_json, json!({ "message": "internal server error" }));
}

#[tokio::test]
async fn toggle_auto_join_domain_missing_team_response_is_not_found() {
    let (status, body_text, _) = response_parts(ToggleAutoJoinDomainError::TeamError(
        TeamError::TeamDoesNotExist,
    ))
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body_text, r#"{"message":"team does not exist"}"#);
}

const USER_ID: &str = "macro|user@example.com";
const ACTING_USER_ID: &str = "macro|acting@example.com";
const INTERNAL_KEY: &str = "valid-internal-key";
/// The person's own API key.
const PERSON_API_KEY: &str = "mak_person";
/// An account manager's key, acting as the same person.
const MANAGER_API_KEY: &str = "mak_manager";
const TEAM_ID: uuid::Uuid = uuid::Uuid::from_u128(42);

#[derive(Clone, Debug, Eq, PartialEq)]
struct TeamReceiptCall {
    user_id: String,
    team_id: String,
    role: TeamRole,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct InviteCall {
    team_id: String,
    emails: Vec<String>,
}

#[derive(Clone, Default)]
struct FakeTeamService {
    user_calls: Arc<Mutex<Vec<String>>>,
    /// The service methods a request reached, for the routes an account
    /// manager is refused.
    reached: Arc<Mutex<Vec<&'static str>>>,
    team_receipt_calls: Arc<Mutex<Vec<TeamReceiptCall>>>,
    invite_calls: Arc<Mutex<Vec<InviteCall>>>,
}

impl FakeTeamService {
    fn reach(&self, method: &'static str) {
        self.reached
            .lock()
            .expect("reached lock poisoned")
            .push(method);
    }

    fn reached(&self) -> Vec<&'static str> {
        self.reached.lock().expect("reached lock poisoned").clone()
    }

    fn invite_calls(&self) -> Vec<InviteCall> {
        self.invite_calls
            .lock()
            .expect("invite calls lock poisoned")
            .clone()
    }

    fn user_calls(&self) -> Vec<String> {
        self.user_calls
            .lock()
            .expect("user calls lock poisoned")
            .clone()
    }

    fn team_receipt_calls(&self) -> Vec<TeamReceiptCall> {
        self.team_receipt_calls
            .lock()
            .expect("team receipt calls lock poisoned")
            .clone()
    }
}

impl TeamService<stripe_sdk_types::StripeSdk> for FakeTeamService {
    async fn create_team(
        &self,
        _user_id: &MacroUserIdStr<'_>,
        _team_name: &str,
        _subscription_id: Option<&SubscriptionId>,
        _allow_domain_join: bool,
    ) -> Result<Team, CreateTeamError> {
        panic!("unexpected create_team call")
    }

    async fn is_user_premium(
        &self,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<SubscriptionId>, TeamError> {
        panic!("unexpected is_user_premium call")
    }

    async fn invite_users_to_team(
        &self,
        entity_access_receipt: EntityAccessReceipt<MemberTeamRole>,
        invites: non_empty::NonEmpty<&[Email<Lowercase<'_>>]>,
        _is_agent: bool,
    ) -> Result<Vec<TeamInvite<'_>>, InviteUsersToTeamError> {
        self.reach("invite_users_to_team");
        self.invite_calls
            .lock()
            .expect("invite calls lock poisoned")
            .push(InviteCall {
                team_id: entity_access_receipt.entity().entity_id.clone(),
                emails: invites
                    .iter()
                    .map(|email| email.as_ref().to_owned())
                    .collect(),
            });
        // No new invites: the handler answers 304.
        Ok(Vec::new())
    }

    async fn remove_user_from_team(
        &self,
        _entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), RemoveUserFromTeamError> {
        self.reach("remove_user_from_team");
        Ok(())
    }

    async fn reject_invitation(
        &self,
        _user_id: &MacroUserIdStr<'_>,
        _team_invite_id: &uuid::Uuid,
    ) -> Result<(), RemoveTeamInviteError> {
        panic!("unexpected reject_invitation call")
    }

    async fn delete_team_invite(
        &self,
        _entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        _team_invite_id: &uuid::Uuid,
    ) -> Result<(), RemoveTeamInviteError> {
        panic!("unexpected delete_team_invite call")
    }

    async fn delete_team(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::OwnerTeamRole>,
    ) -> Result<(), DeleteTeamError> {
        self.reach("delete_team");
        Ok(())
    }

    async fn join_team(
        &self,
        _team_invite_id: &uuid::Uuid,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<TeamMember<'_>, JoinTeamError> {
        self.reach("join_team");
        Err(JoinTeamError::TeamError(TeamError::TeamInviteDoesNotExist))
    }

    async fn revoke_permissions_for_team_members(
        &self,
        _team_id: &team_id::TeamId,
    ) -> Result<(), RevokePermissionsForTeamMembersError> {
        panic!("unexpected revoke_permissions_for_team_members call")
    }

    async fn restore_permissions_for_team_members(
        &self,
        _team_id: &team_id::TeamId,
        _started: Option<teams_core::open_seat_release::SubscriptionStart>,
    ) -> Result<(), RestorePermissionsForTeamMembersError> {
        panic!("unexpected restore_permissions_for_team_members call")
    }

    async fn team_subscription_id(
        &self,
        _team_id: &team_id::TeamId,
    ) -> Result<Option<SubscriptionId>, TeamError> {
        panic!("unexpected team_subscription_id call")
    }

    async fn patch_team_subscription_id(
        &self,
        _team_id: &team_id::TeamId,
        _subscription_id: &SubscriptionId,
    ) -> Result<(), TeamError> {
        panic!("unexpected patch_team_subscription_id call")
    }

    async fn patch_team_payment_status(
        &self,
        _team_id: &team_id::TeamId,
        _paying: bool,
    ) -> Result<(), TeamError> {
        panic!("unexpected patch_team_payment_status call")
    }

    async fn get_team(
        &self,
        _entity_access_receipt: EntityAccessReceipt<entity_access_core::models::MemberTeamRole>,
    ) -> Result<TeamWithMembers, TeamError> {
        panic!("unexpected get_team call")
    }

    async fn get_user_teams(&self, user_id: &MacroUserIdStr<'_>) -> Result<Vec<Team>, TeamError> {
        self.user_calls
            .lock()
            .expect("user calls lock poisoned")
            .push(user_id.to_string());
        Ok(Vec::new())
    }

    async fn get_user_invites(
        &self,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<TeamInviteDetails>, TeamError> {
        panic!("unexpected get_user_invites call")
    }

    async fn get_team_invites(
        &self,
        entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
    ) -> Result<Vec<TeamInviteDetails>, TeamError> {
        let user_id = entity_access_receipt
            .get_authenticated_user()
            .expect("team receipts should authenticate a user")
            .to_string();
        let EntityPermission::TeamRole { role } = entity_access_receipt.entity_permission() else {
            panic!("team receipt should contain a team role")
        };
        self.team_receipt_calls
            .lock()
            .expect("team receipt calls lock poisoned")
            .push(TeamReceiptCall {
                user_id,
                team_id: entity_access_receipt.entity().entity_id.clone(),
                role: *role,
            });
        Ok(Vec::new())
    }

    async fn patch_team(
        &self,
        _entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        _req: &PatchTeamRequest,
    ) -> Result<(), TeamError> {
        self.reach("patch_team");
        Ok(())
    }

    async fn set_team_member_plan(
        &self,
        _entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        _user_id: &MacroUserIdStr<'_>,
        _plan: SeatPlan,
    ) -> Result<TeamMember<'static>, SetTeamMemberPlanError> {
        self.reach("set_team_member_plan");
        Err(SetTeamMemberPlanError::TeamNotPaying)
    }

    async fn team_bills_per_seat(&self, _team_id: &team_id::TeamId) -> Result<bool, TeamError> {
        panic!("unexpected team_bills_per_seat call")
    }

    async fn billable_seat_count(&self, _team_id: &uuid::Uuid) -> Result<u64, TeamError> {
        panic!("unexpected billable_seat_count call")
    }

    async fn restore_member_seat_roles(
        &self,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), teams_core::model::RestorePermissionsForTeamMembersError> {
        panic!("unexpected restore_member_seat_roles call")
    }

    async fn get_team_user_permissions(
        &self,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<HashSet<PermissionId>, TeamError> {
        panic!("unexpected get_team_user_permissions call")
    }

    async fn set_team_crm_enabled(
        &self,
        _entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        _enabled: bool,
        _backfill: bool,
    ) -> Result<PatchTeamCrmSettingsResponse, TeamError> {
        panic!("unexpected set_team_crm_enabled call")
    }

    async fn toggle_auto_join_domain(
        &self,
        _entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
    ) -> Result<Option<String>, ToggleAutoJoinDomainError> {
        self.reach("toggle_auto_join_domain");
        Ok(None)
    }

    async fn toggle_allow_non_admin_invites(
        &self,
        _entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
    ) -> Result<bool, TeamError> {
        self.reach("toggle_allow_non_admin_invites");
        Ok(true)
    }

    async fn remove_user_from_all_teams(
        &self,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), teams_core::model::RemoveUserFromAllTeamsError> {
        panic!("unexpected remove_user_from_all_teams call")
    }

    async fn try_join_team_by_domain(
        &self,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<TeamMember<'static>>, JoinTeamDirectlyError> {
        panic!("unexpected try_join_team_by_domain call")
    }

    async fn add_team_agent(
        &self,
        _entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        _agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<TeamMember<'static>, JoinTeamDirectlyError> {
        panic!("unexpected add_team_agent call")
    }

    async fn undo_team_agent_join(
        &self,
        _entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        _agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), RemoveUserFromTeamError> {
        panic!("unexpected undo_team_agent_join call")
    }

    async fn remove_team_agent(
        &self,
        _entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
        _agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), RemoveUserFromTeamError> {
        panic!("unexpected remove_team_agent call")
    }

    async fn take_back_team_agent(
        &self,
        _team_id: uuid::Uuid,
        _agent_user_id: &MacroUserIdStr<'_>,
        _removed_by: MacroUserIdStr<'static>,
    ) -> Result<(), RemoveUserFromTeamError> {
        panic!("unexpected take_back_team_agent call")
    }
}

impl TeamInviteLinkService for FakeTeamService {
    async fn get_team_invite_link(
        &self,
        _entity_access_receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<Option<TeamInviteLinkToken>, ManageTeamInviteLinkError> {
        panic!("unexpected get_team_invite_link call")
    }

    async fn create_team_invite_link(
        &self,
        _entity_access_receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<TeamInviteLinkToken, ManageTeamInviteLinkError> {
        self.reach("create_team_invite_link");
        Err(ManageTeamInviteLinkError::NonAdminInvitesDisabled)
    }

    async fn delete_team_invite_link(
        &self,
        _entity_access_receipt: EntityAccessReceipt<AdminTeamRole>,
    ) -> Result<(), TeamError> {
        panic!("unexpected delete_team_invite_link call")
    }

    async fn get_team_by_invite_link(
        &self,
        _token: &TeamInviteLinkToken,
    ) -> Result<TeamInviteLinkTeam, JoinTeamByInviteLinkError> {
        panic!("unexpected get_team_by_invite_link call")
    }

    async fn join_team_by_invite_link(
        &self,
        _token: &TeamInviteLinkToken,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<JoinTeamByInviteLinkOutcome, JoinTeamByInviteLinkError> {
        self.reach("join_team_by_invite_link");
        Err(JoinTeamByInviteLinkError::LinkNotFound)
    }
}

#[derive(Clone, Default)]
struct FakeEntityAccessService {
    membership: Option<(String, TeamRole)>,
}

impl FakeEntityAccessService {
    fn with_membership(user_id: &str, role: TeamRole) -> Self {
        Self {
            membership: Some((user_id.to_string(), role)),
        }
    }
}

impl EntityAccessService for FakeEntityAccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        panic!("unexpected generate_entity_access_receipt call")
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        panic!("unexpected generate_bot_entity_access_receipt call")
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        panic!("unexpected get_access_level call")
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        panic!("unexpected check_access call")
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        panic!("unexpected check_public_access call")
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        panic!("unexpected get_entity_permission call")
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, uuid::Uuid, TeamRole), AccessError> {
        panic!("unexpected get_crm_entity_permission_with_team call")
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        panic!("unexpected get_users_by_entity call")
    }

    async fn get_call_channel(
        &self,
        _call_id: &uuid::Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        panic!("unexpected get_call_channel call")
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &uuid::Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        panic!("unexpected get_call_channel_by_channel_id call")
    }

    async fn get_user_team(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        let Some((member_id, role)) = &self.membership else {
            return Ok(None);
        };
        if member_id != user_id.as_ref() {
            return Ok(None);
        }
        Ok(Some(UserTeamInfo {
            team_id: TEAM_ID,
            role: *role,
        }))
    }
}

#[derive(Clone, Default)]
struct FakeAuthorizationService;

impl MacroAuthorizationService for FakeAuthorizationService {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if jwt == "valid" {
            return Ok(user_context(USER_ID));
        }
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        // `agent` and `routine` stand for a Macro API JWT signed for an agent
        // or a routine run, acting as the same user as `valid`.
        let (credential, agent, routine) = match jwt {
            "agent" => ("valid", Some(bot_id::MACRO_AI_BOT_ID), None),
            "routine" => ("valid", None, Some(uuid::Uuid::nil())),
            other => (other, None, None),
        };
        self.authorize(credential).await.map(|context| {
            let mut credential =
                macro_authorization_core::models::ValidatedCredential::session(context);
            if agent.is_some() || routine.is_some() {
                credential.origin = macro_authorization_core::models::CredentialOrigin::MacroApiJwt;
            }
            credential.identity.agent_id = agent;
            credential.identity.routine_id = routine;
            credential
        })
    }

    /// `MANAGER_API_KEY` (also `MANAGER_KEY`) is an account manager's credential
    /// for `USER_ID`; `PERSON_API_KEY` is `USER_ID`'s own key.
    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<
        macro_authorization_core::models::AuthorizedUserApiKey,
        Report<MacroAuthorizationError>,
    > {
        let account_manager = match api_key {
            PERSON_API_KEY => None,
            MANAGER_API_KEY => Some(macro_authorization_core::models::AccountManagerCredential {
                grant_id: uuid::Uuid::nil(),
                manager_user_id: MacroUserIdStr::parse_from_str("macro|manager@example.com")
                    .expect("valid Macro user id")
                    .into_owned(),
                via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                scopes: macro_authorization_core::models::ScopeSet::ALL,
            }),
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(macro_authorization_core::models::AuthorizedUserApiKey {
            user_context: user_context(USER_ID),
            account_manager,
        })
    }

    async fn authorize_internal(
        &self,
        provided_key: &str,
        claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        if provided_key != INTERNAL_KEY {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(claims.user_id.as_deref().map(user_context))
    }
}

const MANAGER_KEY: &str = "mak_manager";

fn user_context(user_id: &str) -> UserContext {
    UserContext {
        user_id: user_id.to_string(),
        fusion_user_id: "fusion-user-id".to_string(),
        organization_id: None,
        permissions: None,
    }
}

fn router(service: FakeTeamService, entity_access: FakeEntityAccessService) -> Router {
    teams_router(TeamRouterState {
        service: Arc::new(service),
        entity_access_service: Arc::new(entity_access),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorizationService)),
    })
}

fn get_user_teams_request() -> axum::http::request::Builder {
    Request::get("/user")
}

#[tokio::test]
async fn teams_router_authorizes_bearer_credentials() {
    let service = FakeTeamService::default();
    let response = router(service.clone(), FakeEntityAccessService::default())
        .oneshot(
            get_user_teams_request()
                .header(header::AUTHORIZATION, "Bearer valid")
                .body(Body::empty())
                .expect("request should be valid"),
        )
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(service.user_calls(), vec![USER_ID]);
}

#[tokio::test]
async fn teams_router_rejects_missing_credentials() {
    let service = FakeTeamService::default();
    let response = router(service.clone(), FakeEntityAccessService::default())
        .oneshot(
            get_user_teams_request()
                .body(Body::empty())
                .expect("request should be valid"),
        )
        .await
        .expect("router should respond");
    let (status, body, _) = response_parts(response).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, r#"{"message":"unauthorized"}"#);
    assert!(service.user_calls().is_empty());
}

#[tokio::test]
async fn teams_router_accepts_internal_acting_user_credentials() {
    let service = FakeTeamService::default();
    let response = router(service.clone(), FakeEntityAccessService::default())
        .oneshot(
            get_user_teams_request()
                .header(INTERNAL_API_KEY_HEADER, INTERNAL_KEY)
                .header(INTERNAL_MACRO_USER_ID_HEADER, ACTING_USER_ID)
                .body(Body::empty())
                .expect("request should be valid"),
        )
        .await
        .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(service.user_calls(), vec![ACTING_USER_ID]);
}

#[tokio::test]
async fn teams_router_uses_entity_access_team_receipts() {
    let admin_service = FakeTeamService::default();
    let admin_response = router(
        admin_service.clone(),
        FakeEntityAccessService::with_membership(USER_ID, TeamRole::Admin),
    )
    .oneshot(
        Request::get("/invites")
            .header(header::AUTHORIZATION, "Bearer valid")
            .body(Body::empty())
            .expect("request should be valid"),
    )
    .await
    .expect("router should respond");

    assert_eq!(admin_response.status(), StatusCode::OK);
    assert_eq!(
        admin_service.team_receipt_calls(),
        vec![TeamReceiptCall {
            user_id: USER_ID.to_string(),
            team_id: TEAM_ID.to_string(),
            role: TeamRole::Admin,
        }]
    );

    let member_service = FakeTeamService::default();
    let member_response = router(
        member_service.clone(),
        FakeEntityAccessService::with_membership(USER_ID, TeamRole::Member),
    )
    .oneshot(
        Request::get("/invites")
            .header(header::AUTHORIZATION, "Bearer valid")
            .body(Body::empty())
            .expect("request should be valid"),
    )
    .await
    .expect("router should respond");

    assert_eq!(member_response.status(), StatusCode::UNAUTHORIZED);
    assert!(member_service.team_receipt_calls().is_empty());
}

#[tokio::test]
async fn premium_user_authorization_rejection_preserves_response() {
    let rejection = PremiumUserRejection::Authorization(MacroAuthorizationRejection {
        status: StatusCode::FORBIDDEN,
        message: "authorization denied".into(),
        account_manager_scope: None,
    });
    let (status, body, _) = response_parts(rejection).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, r#"{"message":"authorization denied"}"#);
}

const OTHER_TEAM_ID: uuid::Uuid = uuid::Uuid::from_u128(43);
const NOT_CURRENT_TEAM_BODY: &str =
    r#"{"message":"the requested team is not the caller's current team"}"#;

fn invite_request(body: Value) -> Request<Body> {
    Request::post("/invite")
        .header(header::AUTHORIZATION, "Bearer valid")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .expect("request should be valid")
}

fn team_invites_request(query: &str) -> Request<Body> {
    Request::get(format!("/invites{query}"))
        .header(header::AUTHORIZATION, "Bearer valid")
        .body(Body::empty())
        .expect("request should be valid")
}

#[tokio::test]
async fn invite_to_team_refuses_a_team_other_than_the_callers() {
    let service = FakeTeamService::default();
    let response = router(
        service.clone(),
        FakeEntityAccessService::with_membership(USER_ID, TeamRole::Member),
    )
    .oneshot(invite_request(json!({
        "invites": [{ "email": "new@example.com" }],
        "team_id": OTHER_TEAM_ID.to_string(),
    })))
    .await
    .expect("router should respond");
    let (status, body, _) = response_parts(response).await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body, NOT_CURRENT_TEAM_BODY);
    assert!(service.invite_calls().is_empty());
}

#[tokio::test]
async fn invite_to_team_sends_to_the_named_current_team() {
    let service = FakeTeamService::default();
    let response = router(
        service.clone(),
        FakeEntityAccessService::with_membership(USER_ID, TeamRole::Member),
    )
    .oneshot(invite_request(json!({
        "invites": [{ "email": "New@Example.com" }],
        "team_id": TEAM_ID.to_string(),
    })))
    .await
    .expect("router should respond");

    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        service.invite_calls(),
        vec![InviteCall {
            team_id: TEAM_ID.to_string(),
            emails: vec!["new@example.com".to_string()],
        }]
    );
}

#[tokio::test]
async fn invite_to_team_without_a_team_id_uses_the_current_team() {
    let service = FakeTeamService::default();
    let response = router(
        service.clone(),
        FakeEntityAccessService::with_membership(USER_ID, TeamRole::Member),
    )
    .oneshot(invite_request(json!({
        "invites": [{ "email": "new@example.com" }],
    })))
    .await
    .expect("router should respond");

    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        service.invite_calls(),
        vec![InviteCall {
            team_id: TEAM_ID.to_string(),
            emails: vec!["new@example.com".to_string()],
        }]
    );
}

#[tokio::test]
async fn get_team_invites_refuses_a_team_other_than_the_callers() {
    let service = FakeTeamService::default();
    let response = router(
        service.clone(),
        FakeEntityAccessService::with_membership(USER_ID, TeamRole::Admin),
    )
    .oneshot(team_invites_request(&format!("?team_id={OTHER_TEAM_ID}")))
    .await
    .expect("router should respond");
    let (status, body, _) = response_parts(response).await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body, NOT_CURRENT_TEAM_BODY);
    assert!(service.team_receipt_calls().is_empty());
}

#[tokio::test]
async fn get_team_invites_reads_the_named_current_team() {
    let service = FakeTeamService::default();
    let response = router(
        service.clone(),
        FakeEntityAccessService::with_membership(USER_ID, TeamRole::Admin),
    )
    .oneshot(team_invites_request(&format!("?team_id={TEAM_ID}")))
    .await
    .expect("router should respond");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        service.team_receipt_calls(),
        vec![TeamReceiptCall {
            user_id: USER_ID.to_string(),
            team_id: TEAM_ID.to_string(),
            role: TeamRole::Admin,
        }]
    );
}

/// Joining a team, inviting people, minting a lasting join link, changing
/// roles or plans, and opening the team to a domain or to members' invites
/// decide who reaches the team: only a person does those, whatever the program's credential or
/// the code-mode header says. The fake service panics if any is reached.
#[tokio::test]
async fn a_program_cannot_invite_or_change_who_is_on_the_team() {
    for (program, bearer, code_execution) in [
        ("an agent run", "agent", false),
        ("an owner-identity routine run", "routine", false),
        ("the code-mode runtime", "valid", true),
    ] {
        let routes: [(&str, &str, &str); 8] = [
            ("GET", "/join/00000000-0000-0000-0000-000000000001", ""),
            (
                "POST",
                "/invite-link/join",
                r#"{"token": "join-link-token"}"#,
            ),
            (
                "POST",
                "/invite",
                r#"{"invites": [{"email": "new@example.com"}]}"#,
            ),
            ("POST", "/invite-link", ""),
            ("PATCH", "/", r#"{"name": "Renamed"}"#),
            (
                "PATCH",
                "/members/macro%7Cother%40example.com/plan",
                r#"{"plan": "max"}"#,
            ),
            ("POST", "/auto-join-domain/toggle", ""),
            ("POST", "/non-admin-invites/toggle", ""),
        ];
        for (method, uri, body) in routes {
            let mut request = Request::builder()
                .method(method)
                .uri(uri)
                .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                .header(header::CONTENT_TYPE, "application/json");
            if code_execution {
                request = request.header(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1");
            }
            let response = router(
                FakeTeamService::default(),
                FakeEntityAccessService::with_membership(USER_ID, TeamRole::Owner),
            )
            .oneshot(request.body(Body::from(body)).unwrap())
            .await
            .expect("router should respond");

            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "{program} {method} {uri}"
            );
        }
    }
}

/// An account manager's credential authenticates as the person, but another
/// account's agent holds it: it can't decide who reaches the person's team.
#[tokio::test]
async fn an_account_manager_cannot_invite_or_change_who_is_on_the_team() {
    let routes: [(&str, &str, &str); 8] = [
        ("GET", "/join/00000000-0000-0000-0000-000000000001", ""),
        (
            "POST",
            "/invite-link/join",
            r#"{"token": "join-link-token"}"#,
        ),
        (
            "POST",
            "/invite",
            r#"{"invites": [{"email": "new@example.com"}]}"#,
        ),
        ("POST", "/invite-link", ""),
        ("PATCH", "/", r#"{"name": "Renamed"}"#),
        (
            "PATCH",
            "/members/macro%7Cother%40example.com/plan",
            r#"{"plan": "max"}"#,
        ),
        ("POST", "/auto-join-domain/toggle", ""),
        ("POST", "/non-admin-invites/toggle", ""),
    ];
    for (method, uri, body) in routes {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(
                macro_authorization_inbound::USER_API_KEY_HEADER,
                MANAGER_KEY,
            )
            .header(header::CONTENT_TYPE, "application/json");
        let response = router(
            FakeTeamService::default(),
            FakeEntityAccessService::with_membership(USER_ID, TeamRole::Owner),
        )
        .oneshot(request.body(Body::from(body)).unwrap())
        .await
        .expect("router should respond");

        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {uri}");
    }
}

/// The guard covers only the routes that grant access: reading or deleting
/// the join link stays open to a program, and no credential is still a 401.
#[tokio::test]
async fn reading_the_join_link_stays_open_and_no_credential_is_unauthorized() {
    for (method, bearer) in [
        ("GET", Some("agent")),
        ("DELETE", Some("agent")),
        ("POST", None),
    ] {
        let mut request = Request::builder().method(method).uri("/invite-link");
        if let Some(bearer) = bearer {
            request = request.header(header::AUTHORIZATION, format!("Bearer {bearer}"));
        }
        let response = router(
            FakeTeamService::default(),
            FakeEntityAccessService::default(),
        )
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .expect("router should respond");

        assert_ne!(
            response.status(),
            StatusCode::FORBIDDEN,
            "{method} {bearer:?}"
        );
        if bearer.is_none() {
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        }
    }
}

/// Routes whose effect outlasts an account manager's revocation, moves money,
/// or can't be undone, with the service method each reaches.
const ACCOUNT_MANAGER_REFUSED_ROUTES: [(&str, &str, &str, &str); 12] = [
    (
        "GET",
        "/join/00000000-0000-0000-0000-000000000001",
        "",
        "join_team",
    ),
    (
        "POST",
        "/invite-link/join",
        r#"{"token": "00000000-0000-0000-0000-000000000002"}"#,
        "join_team_by_invite_link",
    ),
    (
        "POST",
        "/invite",
        r#"{"invites": [{"email": "new@example.com"}]}"#,
        "invite_users_to_team",
    ),
    ("POST", "/invite-link", "", "create_team_invite_link"),
    (
        "POST",
        "/auto-join-domain/toggle",
        "",
        "toggle_auto_join_domain",
    ),
    (
        "PATCH",
        "/",
        r#"{"user_role_updates": [{"team_user_id": "macro|other@example.com", "role": "admin"}]}"#,
        "patch_team",
    ),
    (
        "PATCH",
        "/",
        r#"{"default_link_share": "PUBLIC"}"#,
        "patch_team",
    ),
    (
        "PATCH",
        "/",
        r#"{"member_crm_access": {"user_id": "macro|other@example.com", "enabled": true}}"#,
        "patch_team",
    ),
    (
        "POST",
        "/non-admin-invites/toggle",
        "",
        "toggle_allow_non_admin_invites",
    ),
    ("DELETE", "/", "", "delete_team"),
    (
        "DELETE",
        "/remove/macro%7Cother%40example.com",
        "",
        "remove_user_from_team",
    ),
    (
        "PATCH",
        "/members/macro%7Cother%40example.com/plan",
        r#"{"plan": "max"}"#,
        "set_team_member_plan",
    ),
];

fn credential_request(
    method: &str,
    uri: &str,
    body: &str,
    credential: (&str, &str),
) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(credential.0, credential.1)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .expect("request should be valid")
}

/// An account manager's key acting as an owner is refused, before the
/// service, on every route that changes who is on the team, what it pays, or
/// whether it exists; the person's session and own API key reach the service.
/// Routes behind the team's program guard refuse it there first, since a
/// manager counts as an agent's program.
#[tokio::test]
async fn an_account_manager_cannot_change_who_is_on_the_team() {
    let refusals = [
        json!({ "message": macro_authorization_inbound::ACCOUNT_MANAGER_REFUSAL }),
        json!({ "message": macro_authorization_inbound::ACCOUNT_MANAGER_NEVER_REFUSAL }),
        json!({ "message": super::PROGRAM_TEAM_REFUSAL }),
    ];
    for (method, uri, body, service_method) in ACCOUNT_MANAGER_REFUSED_ROUTES {
        let service = FakeTeamService::default();
        let response = router(
            service.clone(),
            FakeEntityAccessService::with_membership(USER_ID, TeamRole::Owner),
        )
        .oneshot(credential_request(
            method,
            uri,
            body,
            (
                macro_authorization_inbound::USER_API_KEY_HEADER,
                MANAGER_API_KEY,
            ),
        ))
        .await
        .expect("router should respond");
        let (status, _, body_json) = response_parts(response).await;

        assert_eq!(status, StatusCode::FORBIDDEN, "manager {method} {uri}");
        assert!(
            refusals.contains(&body_json),
            "manager {method} {uri}: {body_json}"
        );
        assert!(service.reached().is_empty(), "manager {method} {uri}");

        for credential in [
            (header::AUTHORIZATION.as_str(), "Bearer valid"),
            (
                macro_authorization_inbound::USER_API_KEY_HEADER,
                PERSON_API_KEY,
            ),
        ] {
            let service = FakeTeamService::default();
            let response = router(
                service.clone(),
                FakeEntityAccessService::with_membership(USER_ID, TeamRole::Owner),
            )
            .oneshot(credential_request(method, uri, body, credential))
            .await
            .expect("router should respond");

            assert_eq!(
                service.reached(),
                vec![service_method],
                "{} {method} {uri}: {}",
                credential.0,
                response.status()
            );
        }
    }
}

/// A team patch (even a rename) is behind the team's program guard, so an
/// account manager, which counts as an agent's program, is refused it too.
#[tokio::test]
async fn an_account_manager_cannot_patch_the_team() {
    let service = FakeTeamService::default();
    let response = router(
        service.clone(),
        FakeEntityAccessService::with_membership(USER_ID, TeamRole::Owner),
    )
    .oneshot(credential_request(
        "PATCH",
        "/",
        r#"{"name": "Renamed"}"#,
        (
            macro_authorization_inbound::USER_API_KEY_HEADER,
            MANAGER_API_KEY,
        ),
    ))
    .await
    .expect("router should respond");

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(service.reached().is_empty());
}

/// Teams are outside every scope a manager's grant can hold, so even a
/// read is refused to its key.
#[tokio::test]
async fn an_account_manager_cannot_read_the_team() {
    let service = FakeTeamService::default();
    let response = router(
        service.clone(),
        FakeEntityAccessService::with_membership(USER_ID, TeamRole::Admin),
    )
    .oneshot(credential_request(
        "GET",
        "/invites",
        "",
        (
            macro_authorization_inbound::USER_API_KEY_HEADER,
            MANAGER_API_KEY,
        ),
    ))
    .await
    .expect("router should respond");

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

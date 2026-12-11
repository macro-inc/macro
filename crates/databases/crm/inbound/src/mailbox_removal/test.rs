use std::sync::{Arc, Mutex};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use chrono::Utc;
use entity_access_core::models::{AccessLevel, MemberTeamRole, TeamRole};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::{
        CODE_EXECUTION_HEADER, INTERNAL_API_KEY_HEADER, INTERNAL_MACRO_USER_ID_HEADER,
        MacroAuthorizationState,
    },
};

use super::{RemovalRouterState, router};
use crate::axum_extractors::test::{
    AGENT_TOKEN, API_TOKEN, FakeEntityAccessService, FakeJwtValidator, INTERNAL_KEY, USER_ID,
    VALID_TOKEN,
};
use crm_core::{
    auth::CrmTeamReceipt,
    mailbox_removal::{
        RecordRemoval, RecordRemovalDetail, RemovalCommand, RemovalError, RemovalOutcome,
        RemovalPreview, RemovedRecord, RestoreOutcome, SharedMailbox,
        deletion::{DeletionCommand, DeletionOutcome, DeletionPreview},
        service::MailboxRemovals,
    },
};

/// Deletes whatever it is asked to and remembers each deletion.
#[derive(Default)]
struct Deletions(Mutex<Vec<DeletionCommand>>);

impl Deletions {
    fn made(&self) -> usize {
        self.0.lock().map_or(0, |made| made.len())
    }
}

impl MailboxRemovals for Deletions {
    async fn shared_mailboxes(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<SharedMailbox>, RemovalError> {
        Err(RemovalError::RemovalUnavailable)
    }

    async fn preview(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        _: Uuid,
    ) -> Result<RemovalPreview, RemovalError> {
        Err(RemovalError::RemovalUnavailable)
    }

    async fn remove(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        _: &RemovalCommand,
    ) -> Result<RemovalOutcome, RemovalError> {
        Err(RemovalError::RemovalUnavailable)
    }

    async fn removals(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Vec<RecordRemoval>, RemovalError> {
        Err(RemovalError::RemovalUnavailable)
    }

    async fn removal(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        _: Uuid,
    ) -> Result<RecordRemovalDetail, RemovalError> {
        Err(RemovalError::RemovalUnavailable)
    }

    async fn restore(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        _: Uuid,
        _: Option<&[RemovedRecord]>,
    ) -> Result<RestoreOutcome, RemovalError> {
        Err(RemovalError::RemovalUnavailable)
    }

    async fn preview_deletion(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        _: &[RemovedRecord],
    ) -> Result<DeletionPreview, RemovalError> {
        Err(RemovalError::RemovalUnavailable)
    }

    async fn delete(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
        command: &DeletionCommand,
    ) -> Result<DeletionOutcome, RemovalError> {
        self.0
            .lock()
            .map_err(|_| RemovalError::RemovalUnavailable)?
            .push(command.clone());
        Ok(DeletionOutcome {
            removal_id: Uuid::now_v7(),
            companies: Vec::new(),
            contacts: Vec::new(),
            blocked_domains: Vec::new(),
            purge_after: Utc::now(),
        })
    }
}

fn app(deletions: Arc<Deletions>) -> Router {
    let authorization = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator,
        InternalAuthConfig {
            api_key: INTERNAL_KEY.to_string(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    );
    router(RemovalRouterState {
        removals: deletions,
        entity_access: Arc::new(
            FakeEntityAccessService::with_access_level(AccessLevel::Edit).in_team(TeamRole::Owner),
        ),
        authorization: MacroAuthorizationState::new(Arc::new(authorization)),
    })
}

#[derive(Clone, Copy, Debug)]
enum Caller {
    Person,
    Agent,
    ApiToken,
    CodeExecution,
    InternalService,
}

async fn delete_as(router: &Router, caller: Caller) -> (StatusCode, Value) {
    let request =
        Request::post("/record-deletions").header(header::CONTENT_TYPE, "application/json");
    let bearer = |token: &str| format!("Bearer {token}");
    let request = match caller {
        Caller::Person => request.header(header::AUTHORIZATION, bearer(VALID_TOKEN)),
        Caller::Agent => request.header(header::AUTHORIZATION, bearer(AGENT_TOKEN)),
        Caller::ApiToken => request.header(header::AUTHORIZATION, bearer(API_TOKEN)),
        Caller::CodeExecution => request
            .header(header::AUTHORIZATION, bearer(VALID_TOKEN))
            .header(CODE_EXECUTION_HEADER, "1"),
        Caller::InternalService => request
            .header(INTERNAL_API_KEY_HEADER, INTERNAL_KEY)
            .header(INTERNAL_MACRO_USER_ID_HEADER, USER_ID),
    };
    let body = json!({
        "records": [{"type": "company", "id": Uuid::now_v7()}],
        "revision": "r1",
        "requestKey": Uuid::now_v7(),
    });
    let response = router
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn only_the_persons_own_session_deletes_records() {
    let deletions = Arc::new(Deletions::default());
    let router = app(deletions.clone());

    for caller in [
        Caller::Agent,
        Caller::ApiToken,
        Caller::CodeExecution,
        Caller::InternalService,
    ] {
        let (status, body) = delete_as(&router, caller).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{caller:?}");
        assert_eq!(body["code"], "confirmation_required", "{caller:?}");
    }
    assert_eq!(deletions.made(), 0);

    let (status, _) = delete_as(&router, Caller::Person).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deletions.made(), 1);
}

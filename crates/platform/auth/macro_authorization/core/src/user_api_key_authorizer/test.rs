use std::sync::{Arc, Mutex};

use super::*;
use crate::{
    models::{
        AccountManagerCredential, AccountManagerRequest, AccountManagerVia, ResolvedApiKeyUser,
    },
    ports::UserApiKeyAuthorizationRepo,
};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

const API_KEY: &str = "mak_test_secret";
const USER_ID: &str = "macro|api-key@example.com";
const FUSION_USER_ID: &str = "fusion-api-key-user";
const ORGANIZATION_ID: i32 = 42;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Failure {
    FindKeyOwner,
}

#[derive(Clone)]
struct FakeRepo {
    owner: Option<ResolvedApiKeyUser>,
    delegated_owner: Option<ResolvedApiKeyUser>,
    delegations: Arc<Mutex<Vec<(String, Uuid)>>>,
    failure: Option<Failure>,
    keys: Arc<Mutex<Vec<String>>>,
    used_grants: Arc<Mutex<Vec<Uuid>>>,
    requests: Arc<Mutex<Vec<AccountManagerRequest>>>,
}

impl FakeRepo {
    fn found() -> Self {
        Self {
            owner: Some(resolved_user()),
            delegated_owner: None,
            delegations: Arc::new(Mutex::new(Vec::new())),
            failure: None,
            keys: Arc::new(Mutex::new(Vec::new())),
            used_grants: Arc::new(Mutex::new(Vec::new())),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn missing() -> Self {
        Self {
            owner: None,
            delegated_owner: None,
            delegations: Arc::new(Mutex::new(Vec::new())),
            failure: None,
            keys: Arc::new(Mutex::new(Vec::new())),
            used_grants: Arc::new(Mutex::new(Vec::new())),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn fail() -> Self {
        Self {
            owner: None,
            delegated_owner: None,
            delegations: Arc::new(Mutex::new(Vec::new())),
            failure: Some(Failure::FindKeyOwner),
            keys: Arc::new(Mutex::new(Vec::new())),
            used_grants: Arc::new(Mutex::new(Vec::new())),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn keys(&self) -> Vec<String> {
        self.keys.lock().expect("keys lock poisoned").clone()
    }
}

impl UserApiKeyAuthorizationRepo for FakeRepo {
    type Err = &'static str;

    async fn find_key_owner(&self, api_key: &str) -> Result<Option<ResolvedApiKeyUser>, Self::Err> {
        self.keys
            .lock()
            .expect("keys lock poisoned")
            .push(api_key.to_string());
        if self.failure == Some(Failure::FindKeyOwner) {
            return Err("find key owner failed");
        }
        Ok(self.owner.clone())
    }

    async fn find_delegated_owner(
        &self,
        api_key: &str,
        grant_id: Uuid,
    ) -> Result<Option<ResolvedApiKeyUser>, Self::Err> {
        self.delegations
            .lock()
            .expect("delegations lock poisoned")
            .push((api_key.to_string(), grant_id));
        if self.failure == Some(Failure::FindKeyOwner) {
            return Err("find delegated owner failed");
        }
        Ok(self.delegated_owner.clone())
    }

    async fn mark_account_manager_grant_used(&self, grant_id: Uuid) -> Result<(), Self::Err> {
        self.used_grants
            .lock()
            .expect("used grants lock poisoned")
            .push(grant_id);
        Ok(())
    }

    fn record_account_manager_request(&self, request: AccountManagerRequest) {
        self.requests
            .lock()
            .expect("requests lock poisoned")
            .push(request);
    }
}

fn resolved_user() -> ResolvedApiKeyUser {
    ResolvedApiKeyUser {
        macro_user_id: MacroUserIdStr::try_from(USER_ID.to_string()).expect("valid Macro user id"),
        fusion_user_id: FUSION_USER_ID.to_string(),
        organization_id: Some(ORGANIZATION_ID),
        account_manager: None,
    }
}

#[tokio::test]
async fn found_key_constructs_user_context() {
    let repo = FakeRepo::found();
    let authorizer = UserApiKeyAuthorizerService::new(repo.clone());

    let authorized = authorizer.authorize_user_api_key(API_KEY).await.unwrap();
    assert_eq!(authorized.account_manager, None);
    let context = authorized.user_context;

    assert_eq!(context.user_id, USER_ID);
    assert_eq!(context.fusion_user_id, FUSION_USER_ID);
    assert_eq!(context.organization_id, Some(ORGANIZATION_ID));
    assert_eq!(context.permissions, None);
    assert_eq!(repo.keys(), vec![API_KEY.to_string()]);
}

#[tokio::test]
async fn a_manager_key_acts_as_the_managed_account_and_names_its_holder() {
    let grant_id = Uuid::now_v7();
    let credential = AccountManagerCredential {
        grant_id,
        manager_user_id: MacroUserIdStr::try_from("macro|agent@example.com".to_string())
            .expect("valid Macro user id"),
        via: AccountManagerVia::LegacyKey,
        scopes: crate::models::ScopeSet::ALL,
    };
    let mut repo = FakeRepo::found();
    repo.owner = Some(ResolvedApiKeyUser {
        account_manager: Some(credential.clone()),
        ..resolved_user()
    });

    let authorized = UserApiKeyAuthorizerService::new(repo.clone())
        .authorize_user_api_key(API_KEY)
        .await
        .unwrap();

    assert_eq!(authorized.user_context.user_id, USER_ID);
    assert_eq!(authorized.account_manager, Some(credential));
    assert_eq!(
        *repo.used_grants.lock().expect("used grants lock poisoned"),
        vec![grant_id]
    );
}

#[tokio::test]
async fn missing_key_is_invalid_credentials() {
    let error = UserApiKeyAuthorizerService::new(FakeRepo::missing())
        .authorize_user_api_key(API_KEY)
        .await
        .unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
}

#[tokio::test]
async fn repository_error_is_unavailable() {
    let error = UserApiKeyAuthorizerService::new(FakeRepo::fail())
        .authorize_user_api_key(API_KEY)
        .await
        .unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::Unavailable
    );
}

fn manager(grant_id: Uuid, via: AccountManagerVia) -> AccountManagerCredential {
    AccountManagerCredential {
        grant_id,
        manager_user_id: MacroUserIdStr::try_from("macro|agent@example.com".to_string())
            .expect("valid Macro user id"),
        via,
        scopes: crate::models::ScopeSet::ALL,
    }
}

#[tokio::test]
async fn a_delegated_key_acts_as_the_managed_account_through_its_grant() {
    let grant_id = Uuid::now_v7();
    let credential = manager(grant_id, AccountManagerVia::Delegated);
    let mut repo = FakeRepo::missing();
    repo.delegated_owner = Some(ResolvedApiKeyUser {
        account_manager: Some(credential.clone()),
        ..resolved_user()
    });

    let authorized = UserApiKeyAuthorizerService::new(repo.clone())
        .authorize_delegated_user_api_key(API_KEY, grant_id)
        .await
        .unwrap();

    assert_eq!(authorized.user_context.user_id, USER_ID);
    assert_eq!(authorized.account_manager, Some(credential));
    assert_eq!(
        *repo.delegations.lock().expect("delegations lock poisoned"),
        vec![(API_KEY.to_string(), grant_id)]
    );
    assert_eq!(
        *repo.used_grants.lock().expect("used grants lock poisoned"),
        vec![grant_id]
    );
    // The key's own account is never looked up.
    assert!(repo.keys().is_empty());
}

#[tokio::test]
async fn a_delegated_key_without_its_grant_is_refused_not_the_agent() {
    let grant_id = Uuid::now_v7();
    // No grant found: refused, even though the key alone is valid.
    let error = UserApiKeyAuthorizerService::new(FakeRepo::found())
        .authorize_delegated_user_api_key(API_KEY, grant_id)
        .await
        .unwrap_err();
    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );

    // A repository that answers with something other than this grant's
    // delegation is refused too.
    for owner in [
        resolved_user(),
        ResolvedApiKeyUser {
            account_manager: Some(manager(Uuid::now_v7(), AccountManagerVia::Delegated)),
            ..resolved_user()
        },
        ResolvedApiKeyUser {
            account_manager: Some(manager(grant_id, AccountManagerVia::LegacyKey)),
            ..resolved_user()
        },
    ] {
        let mut repo = FakeRepo::missing();
        repo.delegated_owner = Some(owner);
        let error = UserApiKeyAuthorizerService::new(repo.clone())
            .authorize_delegated_user_api_key(API_KEY, grant_id)
            .await
            .unwrap_err();
        assert_eq!(
            error.current_context(),
            &MacroAuthorizationError::InvalidCredentials
        );
        assert!(
            repo.used_grants
                .lock()
                .expect("used grants lock poisoned")
                .is_empty()
        );
    }
}

#[tokio::test]
async fn a_delegated_repository_error_is_unavailable() {
    let error = UserApiKeyAuthorizerService::new(FakeRepo::fail())
        .authorize_delegated_user_api_key(API_KEY, Uuid::now_v7())
        .await
        .unwrap_err();
    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::Unavailable
    );
}

/// The service hands each manager request to the repository's writer, the
/// same for a delegated request as for a legacy key.
#[test]
fn a_manager_request_reaches_the_repository() {
    let repo = FakeRepo::missing();
    let authorizer = UserApiKeyAuthorizerService::new(repo.clone());
    let grant_id = Uuid::now_v7();

    UserApiKeyAuthorizer::record_account_manager_request(
        &authorizer,
        AccountManagerRequest {
            grant_id,
            method: "GET".to_owned(),
            route: Some("/documents/{id}".to_owned()),
            status_code: Some(200),
            occurred_at: chrono::Utc::now(),
        },
    );

    let requests = repo.requests.lock().expect("requests lock poisoned");
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].grant_id, grant_id);
}

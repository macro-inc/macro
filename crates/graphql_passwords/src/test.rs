use async_graphql::{EmptySubscription, ID, Object, Schema, Value};
use passwords::domain::models::Error;

use crate::{PasswordsMutationRoot, PasswordsViewer, vault_error};

struct Query;
#[Object]
impl Query {
    async fn password_vault(
        &self,
        ctx: &async_graphql::Context<'_>,
        id: ID,
    ) -> async_graphql::Result<Option<crate::GraphqlPasswordVault>> {
        crate::resolve_password_vault(ctx, id).await
    }
}

fn schema() -> Schema<Query, PasswordsMutationRoot, EmptySubscription> {
    Schema::new(Query, PasswordsMutationRoot, EmptySubscription)
}

#[tokio::test]
async fn only_a_signed_in_session_reaches_a_vault() {
    let vault = "00000000-0000-0000-0000-000000000001";
    // No session actor (an API key, a program, a bot or no viewer data at
    // all): no vault, and no domain service is consulted, since none is in
    // the request.
    for viewer in [Some(PasswordsViewer(None)), None] {
        let mut request =
            async_graphql::Request::new(format!(r#"{{ passwordVault(id: "{vault}") {{ id }} }}"#));
        if let Some(viewer) = viewer.clone() {
            request = request.data(viewer);
        }
        let response = schema().execute(request).await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(
            response.data,
            async_graphql::value!({ "passwordVault": Value::Null })
        );

        let mut request = async_graphql::Request::new(format!(
            r#"mutation {{ deletePasswordItem(vaultId: "{vault}", itemId: "{vault}") {{ entityId }} }}"#
        ));
        if let Some(viewer) = viewer {
            request = request.data(viewer);
        }
        let response = schema().execute(request).await;
        assert_eq!(response.errors.len(), 1);
        let extensions = response.errors[0].extensions.as_ref().expect("extensions");
        assert_eq!(extensions.get("code"), Some(&Value::from("NOT_FOUND")));
    }
}

#[test]
fn only_contention_and_outages_are_retryable() {
    for (error, code, retryable) in [
        (Error::Busy, "VAULT_BUSY", true),
        (Error::Unavailable, "UNAVAILABLE", true),
        (Error::SettingUp, "VAULT_SETTING_UP", true),
        (Error::Conflict, "VERSION_CONFLICT", false),
        (Error::FolderMissing, "FOLDER_MISSING", false),
        (Error::NotFound, "NOT_FOUND", false),
        (Error::NotProvisioned, "VAULT_NOT_PROVISIONED", false),
    ] {
        let mapped = vault_error(error);
        let extensions = mapped.extensions.expect("extensions");
        assert_eq!(extensions.get("code"), Some(&Value::from(code)));
        assert_eq!(extensions.get("retryable"), Some(&Value::from(retryable)));
    }
}

#[tokio::test]
async fn a_subscription_without_a_session_actor_is_refused_before_any_read() {
    let schema = Schema::new(
        Query,
        PasswordsMutationRoot,
        crate::PasswordsSubscriptionRoot,
    );
    let request = async_graphql::Request::new(
        r#"subscription { passwordVaultUpdates(vaultId: "00000000-0000-0000-0000-000000000001") { __typename } }"#,
    )
    .data(PasswordsViewer(None));
    let mut stream = schema.execute_stream(request);
    let response = futures::StreamExt::next(&mut stream)
        .await
        .expect("one response");
    assert_eq!(response.errors.len(), 1);
    let extensions = response.errors[0].extensions.as_ref().expect("extensions");
    assert_eq!(extensions.get("code"), Some(&Value::from("NOT_FOUND")));
}

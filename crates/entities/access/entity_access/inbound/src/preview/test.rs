use macro_authorization_core::models::{CredentialOrigin, MacroUserAuthentication};
use macro_user_id::user_id::MacroUserIdStr;
use model_user::UserContext;

use super::*;

const USER_ID: &str = "macro|reader@example.com";

fn user() -> MacroUserAuthentication {
    MacroUserAuthentication {
        origin: CredentialOrigin::Session,
        agent_id: None,
        agent_via: None,
        routine_id: None,
        artifact_id: None,
        macro_user_id: MacroUserIdStr::try_from(USER_ID.to_string()).unwrap(),
        user_context: UserContext {
            user_id: USER_ID.to_string(),
            fusion_user_id: "fusion-user-id".to_string(),
            organization_id: None,
            permissions: None,
        },
    }
}

fn viewer_id(viewer: PreviewViewer<'_>) -> Option<String> {
    match viewer {
        PreviewViewer::User(user) => Some(user.as_ref().to_owned()),
        PreviewViewer::Internal | PreviewViewer::Anonymous => None,
    }
}

#[test]
fn no_credential_is_anonymous() {
    assert!(matches!(preview_viewer(None), PreviewViewer::Anonymous));
}

#[test]
fn signed_in_user_is_that_user() {
    let authorization = UserOrInternalServiceAuthorization::User(user());
    assert_eq!(
        viewer_id(preview_viewer(Some(&authorization))),
        Some(USER_ID.to_owned())
    );
}

#[test]
fn internal_service_acting_for_a_user_is_that_user() {
    let authorization = UserOrInternalServiceAuthorization::Internal(Some(user()));
    assert_eq!(
        viewer_id(preview_viewer(Some(&authorization))),
        Some(USER_ID.to_owned())
    );
}

#[test]
fn internal_service_acting_for_no_user_is_internal() {
    let authorization = UserOrInternalServiceAuthorization::Internal(None);
    assert!(matches!(
        preview_viewer(Some(&authorization)),
        PreviewViewer::Internal
    ));
}

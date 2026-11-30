use super::*;
use crate::fake::pending_consents;
use macro_user_id::cowlike::CowLike as _;

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned()
}

#[tokio::test]
async fn a_consent_is_taken_back_once_by_its_id() {
    let consents = pending_consents();
    let slack = ConnectorId::parse("slack").unwrap();

    let id = consents.begin(&owner(), &slack).await.unwrap();

    assert_eq!(
        consents.take(id.as_str()).await.unwrap(),
        Some(PendingConsent {
            user: owner(),
            app: slack,
        })
    );
    assert_eq!(consents.take(id.as_str()).await.unwrap(), None);
    assert_eq!(consents.take("never-minted").await.unwrap(), None);
}

#[tokio::test]
async fn ids_are_long_url_safe_fresh_and_never_printed() {
    let consents = pending_consents();
    let slack = ConnectorId::parse("slack").unwrap();

    let first = consents.begin(&owner(), &slack).await.unwrap();
    let second = consents.begin(&owner(), &slack).await.unwrap();

    // 32 random bytes, base64url without padding.
    assert_eq!(first.as_str().len(), 43);
    assert!(
        first
            .as_str()
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'),
        "not URL-safe"
    );
    assert_ne!(first.as_str(), second.as_str());
    assert!(!format!("{first:?}").contains(first.as_str()));
}

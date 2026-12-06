use super::*;

fn client(id: &str, secret: &str) -> Client {
    Client {
        id: id.to_owned(),
        secret: Some(Zeroizing::new(secret.to_owned())),
        kind: ClientRegistration::OwnApp,
    }
}

fn secret_of(found: Option<&Client>) -> Option<&str> {
    found.and_then(|client| client.secret.as_deref().map(String::as_str))
}

// Was a bug: Docs and Sheets moved to Drive's client (2026-12-05), and
// their older grants refreshed with the old client's id and the new
// client's secret, which Google refuses: export answered unavailable.
#[test]
fn a_grant_refreshes_with_the_client_that_minted_it() {
    let current = client("drive-client", "drive-secret");
    let retired = [client("old-client", "old-secret")];
    assert_eq!(
        secret_of(own_app_client(Some(&current), &retired, "drive-client")),
        Some("drive-secret")
    );
    assert_eq!(
        secret_of(own_app_client(Some(&current), &retired, "old-client")),
        Some("old-secret")
    );
}

#[test]
fn a_client_connect_no_longer_holds_finds_none() {
    let current = client("drive-client", "drive-secret");
    assert!(own_app_client(Some(&current), &[], "old-client").is_none());
    assert!(own_app_client(None, &[], "old-client").is_none());
    let retired = [client("old-client", "old-secret")];
    assert_eq!(
        secret_of(own_app_client(None, &retired, "old-client")),
        Some("old-secret")
    );
}

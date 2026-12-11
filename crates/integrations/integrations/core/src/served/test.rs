use super::*;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|someone@example.com").unwrap()
}

#[test]
fn the_owner_is_recorded_as_a_hash_of_the_id() {
    let owner = OwnerRef::of(&user());
    assert_eq!(owner.as_str().len(), 64);
    assert!(!owner.as_str().contains("example"));
    assert_eq!(owner, OwnerRef::of(&user()));
}

#[test]
fn a_server_connection_ref_names_neither_the_user_nor_the_url() {
    let reference = ConnectionRef::of_user_server(&user(), "https://mcp.example.com/s/secret/mcp");
    assert!(!reference.as_str().contains("example"));
    assert!(!reference.as_str().contains("secret"));
    assert_ne!(
        reference,
        ConnectionRef::of_user_server(&user(), "https://mcp.example.com/other")
    );
}

#[test]
fn an_api_path_keeps_only_its_first_segment() {
    assert_eq!(
        api_path(
            "https://api.example.com/calendar/v3/calendars/someone@example.com/events?q=secret"
        ),
        "/calendar/{}/{}/{}/{}"
    );
    assert_eq!(
        api_path("https://api.example.org/repos/someone/private-repo/pulls?state=open"),
        "/repos/{}/{}/{}"
    );
    assert_eq!(
        api_path("https://graph.microsoft.com/v1.0/me/drive/root:/Folder/file.docx:/content"),
        "/v1.0/{}/{}/{}/{}/{}/{}"
    );
    assert_eq!(
        api_path("https://api.example.com/someone%40example.com/items"),
        "/{}/{}"
    );
    assert_eq!(api_path("https://api.example.net/v1/search"), "/v1/{}");
    assert_eq!(api_path("https://api.example.com/"), "/");
    assert_eq!(api_path("not a url"), "<unparsed>");
}

#[test]
fn an_unconnected_ref_is_no_source_id() {
    assert!(ConnectionRef::unconnected().is_unconnected());
    assert!(!ConnectionRef::new("apn_123").is_unconnected());
}

#[test]
fn a_server_scope_records_no_integration() {
    let url = crate::models::ServerUrl::parse("https://mcp.example.com/mcp").unwrap();
    let scope = CallScope::new(
        &user(),
        Actor::User,
        &ConnectorKey::Server(url),
        Endpoint::Mcp,
    );
    assert_eq!(scope.integration, None);
}

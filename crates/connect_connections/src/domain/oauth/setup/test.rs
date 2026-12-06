use super::slack_manifest_url;

#[test]
fn the_slack_manifest_link_never_changes() {
    assert_eq!(
        slack_manifest_url(
            &["channels:history".to_owned(), "chat:write".to_owned()],
            "https://connect.example/v1/oauth/callback"
        ),
        concat!(
            "https://api.slack.com/apps?new_app=1&manifest_json=",
            "%7B%22display_information%22%3A%7B%22name%22%3A%22Macro+Connect%22%7D%2C%22oauth_config%22%3A%7B%22redirect_urls%22%3A%5B%22https%3A%2F%2Fconnect.example%2Fv1%2Foauth%2Fcallback%22%5D%2C%22scopes%22%3A%7B%22user%22%3A%5B%22channels%3Ahistory%22%2C%22chat%3Awrite%22%5D%7D%7D%2C%22settings%22%3A%7B%22org_deploy_enabled%22%3Afalse%2C%22socket_mode_enabled%22%3Afalse%2C%22token_rotation_enabled%22%3Afalse%2C%22is_mcp_enabled%22%3Atrue%7D%7D"
        )
    );
}

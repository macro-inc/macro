use super::{Route, Site, well_known};
use crate::{load_profile, observation::Observation, profiles_dir};

#[test]
fn well_known_paths_insert_and_append_the_issuer_path() {
    assert_eq!(
        well_known("oauth-authorization-server", "/"),
        ["/.well-known/oauth-authorization-server"]
    );
    assert_eq!(
        well_known("openid-configuration", "/tenant/"),
        [
            "/.well-known/openid-configuration/tenant",
            "/tenant/.well-known/openid-configuration"
        ]
    );
}

#[test]
fn tenant_connection_has_its_own_resource_and_mcp_route() {
    let profile = load_profile(&profiles_dir().join("zendesk.toml")).unwrap();
    let observed = Observation::load(&profile.discovery.observed).unwrap();
    let origin = "http://127.0.0.1:12345";
    let site = Site::new(&profile, &observed, None, origin);
    let connection = site.connection_url.as_ref().unwrap();
    assert_eq!(
        connection,
        &format!("{origin}/mock-tenant/mcp/01M76TVG5Z88BAPP8TJFE9XEKM")
    );
    assert!(matches!(site.route("/mock-tenant/mcp"), Route::BareMcp));
    assert!(matches!(
        site.route("/mock-tenant/mcp/01M76TVG5Z88BAPP8TJFE9XEKM"),
        Route::Mcp
    ));
    let resource = site
        .documents
        .get("/.well-known/oauth-protected-resource/mock-tenant/mcp/01M76TVG5Z88BAPP8TJFE9XEKM")
        .unwrap();
    assert_eq!(resource["resource"].as_str(), Some(connection.as_str()));
    assert_eq!(
        resource["authorization_servers"][0],
        format!("{origin}/mcp/oauth")
    );
}

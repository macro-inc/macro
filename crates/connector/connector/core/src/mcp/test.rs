use super::fakes::{SERVER, env, u};
use super::oauth::s256;
use super::*;

#[test]
fn pkce_matches_rfc_7636_appendix_b() {
    assert_eq!(
        s256("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

#[test]
fn a_pasted_server_is_its_own_provider() {
    let env = env();
    let (id, spec) = env
        .mcp
        .for_server(&u("https://MCP.example.com/mcp/"))
        .unwrap();
    assert_eq!(id.0, "mcp:mcp.example.com/mcp");
    assert_eq!(spec.info.id, id);
    assert_eq!(spec.info.kind, ProviderKind::Mcp);
    assert_eq!(spec.info.name, "mcp.example.com");
    assert!(matches!(
        env.mcp.for_server(&u("https://127.0.0.1/mcp")),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn a_stored_connection_must_agree_with_its_provider_id() {
    let env = env();
    let id = ProviderId("mcp:mcp.example.com/mcp".into());
    let mut config = ConnectionConfig::default();
    assert!(
        env.mcp
            .for_stored(&ProviderId("notion".into()), &config)
            .is_none()
    );
    assert!(matches!(env.mcp.for_stored(&id, &config), Some(Ok(_))));
    config.0.insert(SERVER_URL.into(), SERVER.into());
    assert!(matches!(env.mcp.for_stored(&id, &config), Some(Ok(_))));
    config
        .0
        .insert(SERVER_URL.into(), "https://other.example.com/mcp".into());
    assert!(matches!(
        env.mcp.for_stored(&id, &config),
        Some(Err(Error::Invalid(_)))
    ));
}

#[test]
fn definitions_that_cant_be_mcp_servers_are_refused() {
    let env = env();
    let def = |yaml: &str| -> ProviderDef { serde_yaml::from_str(yaml).unwrap() };
    let ok = def(
        "id: m\nname: M\nconnect: { kind: mcp_oauth }\napi: { base_url: 'https://mcp.example.com', mcp_endpoint: /mcp, auth: { kind: bearer } }\nscope_descriptions: { 'files:read': Read files }\n",
    );
    let spec = env.mcp.for_def(&ok).unwrap();
    assert_eq!(spec.info.id.0, "m");
    assert_eq!(spec.info.kind, ProviderKind::Mcp);
    assert_eq!(spec.info.scopes.len(), 1);

    for bad in [
        "id: m\nname: M\nconnect: { kind: mcp_oauth }\napi: { base_url: 'https://mcp.example.com', auth: { kind: bearer } }\n",
        "id: m\nname: M\nconnect: { kind: mcp_oauth }\napi: { base_url: 'https://mcp.example.com', mcp_endpoint: /mcp, auth: { kind: basic } }\n",
        "id: m\nname: M\nconnect: { kind: mcp_oauth }\napi: { base_url: 'https://{shop}.example.com', mcp_endpoint: /mcp, auth: { kind: bearer } }\n",
        "id: m\nname: M\nconnect: { kind: mcp_oauth }\napi: { base_url: 'http://mcp.example.com', mcp_endpoint: /mcp, auth: { kind: bearer } }\n",
        "id: m\nname: M\nconnect: { kind: mcp_oauth }\napi: { base_url: 'https://mcp.example.com', mcp_endpoint: /mcp, auth: { kind: bearer } }\nhooks: { connect: nope }\n",
        "id: m\nname: M\nconnect: { kind: form, fields: [], credential: key }\napi: { base_url: 'https://mcp.example.com', mcp_endpoint: /mcp, auth: { kind: bearer } }\n",
    ] {
        assert!(
            matches!(env.mcp.for_def(&def(bad)), Err(Error::Invalid(_))),
            "{bad}"
        );
    }
}

#[test]
fn a_root_server_keeps_its_slash_as_the_resource_a_catalog_sends() {
    // What Connect's rmcp sent: the server URL as `url` serializes it.
    let server = canonical_server_url("https://mcp.apify.com").unwrap();
    assert_eq!(server.to_string(), "https://mcp.apify.com/");
    assert_eq!(server_url::text(&server), "https://mcp.apify.com");
}

#[test]
fn mcp_dcr_does_not_make_a_templated_base_url_a_fixed_server() {
    let env = env();
    // `{` in a path still parses as a URL (percent-encoded), so only the
    // hook's own guard keeps this from becoming a fixed server.
    let def: ProviderDef = serde_yaml::from_str(
        "id: m\nname: M\nconnect: { kind: mcp_oauth }\napi: { base_url: 'https://mcp.example.com/{tenant}', mcp_endpoint: /mcp, auth: { kind: bearer } }\nhooks: { connect: mcp_dcr }\n",
    )
    .unwrap();
    assert!(matches!(env.mcp.for_def(&def), Err(Error::Invalid(_))));
}

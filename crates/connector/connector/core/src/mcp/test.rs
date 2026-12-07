use super::fakes::{CIMD, ORIGIN, SERVER, env, u};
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
fn the_metadata_document_names_itself_and_holds_no_secret() {
    let doc = client_metadata_document(&u(ORIGIN)).unwrap();
    assert_eq!(
        std::str::from_utf8(&doc).unwrap(),
        r#"{"client_id":"https://connect.macro.example/v1/oauth/client-metadata.json","client_name":"Macro Connect","grant_types":["authorization_code","refresh_token"],"redirect_uris":["https://connect.macro.example/v1/oauth/callback"],"response_types":["code"],"token_endpoint_auth_method":"none"}"#
    );
    assert_eq!(client_metadata_url(&u(ORIGIN)).unwrap().as_str(), CIMD);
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

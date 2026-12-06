use serde_json::json;

use super::{Observation, Rewriter};

fn observation() -> Observation {
    serde_json::from_value(json!({
        "mcp_url": "https://mcp.acme.example/mcp",
        "www_authenticate": "Bearer realm=\"OAuth\", resource_metadata=\"https://mcp.acme.example/.well-known/oauth-protected-resource/mcp\"",
        "protected_resource": {
            "resource": "https://mcp.acme.example/mcp",
            "authorization_servers": ["https://auth.acme.example/tenant"],
            "resource_documentation": "https://docs.acme.example/mcp"
        },
        "authorization_server": {
            "issuer": "https://auth.acme.example/tenant",
            "authorization_endpoint": "https://acme.example/oauth/authorize",
            "token_endpoint": "https://api.acme.example:8443/oauth/token/",
            "service_documentation": "https://docs.acme.example/oauth"
        }
    }))
    .unwrap()
}

#[test]
fn vendor_origins_come_from_endpoints_not_documentation_links() {
    let mut origins = observation().vendor_origins();
    origins.sort();
    assert_eq!(
        origins,
        [
            "https://acme.example",
            "https://api.acme.example:8443",
            "https://auth.acme.example",
            "https://mcp.acme.example",
        ]
    );
}

#[test]
fn rewriting_keeps_paths_and_leaves_other_hosts_alone() {
    let rewriter = Rewriter::new(&observation(), "http://127.0.0.1:4000");
    let rewritten = rewriter.json(&observation().authorization_server);
    assert_eq!(
        rewritten,
        json!({
            "issuer": "http://127.0.0.1:4000/tenant",
            "authorization_endpoint": "http://127.0.0.1:4000/oauth/authorize",
            "token_endpoint": "http://127.0.0.1:4000/oauth/token/",
            "service_documentation": "https://docs.acme.example/oauth"
        })
    );
    assert_eq!(
        rewriter.text("https://acme.example"),
        "http://127.0.0.1:4000"
    );
    assert_eq!(
        rewriter.text("https://acme.example.org/x"),
        "https://acme.example.org/x"
    );
}

#[test]
fn rewriting_reaches_inside_a_challenge_header() {
    let observation = observation();
    let rewriter = Rewriter::new(&observation, "http://127.0.0.1:4000");
    assert_eq!(
        rewriter.text(observation.www_authenticate.as_deref().unwrap()),
        "Bearer realm=\"OAuth\", resource_metadata=\"http://127.0.0.1:4000/.well-known/oauth-protected-resource/mcp\""
    );
}

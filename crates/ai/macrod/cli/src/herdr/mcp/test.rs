use super::*;
use serde_json::json;

fn servers(servers: serde_json::Value) -> Vec<McpServer> {
    serde_json::from_value(servers).unwrap()
}

#[test]
fn native_codex_mcp_keeps_headers_out_of_arguments() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = tempfile::tempdir().unwrap();
    let prepared = codex(root.path(), &servers(json!([
        {"name":"macro.tools", "type":"http", "url":"https://example.com/mcp", "headers":[{"name":"Authorization","value":"Bearer private-test-token"}]},
    ]))).unwrap();
    assert!(!prepared.args.join(" ").contains("private-"));
    for pair in prepared.args.chunks_exact(2) {
        let config: toml::Value = toml::from_str(&pair[1]).unwrap();
        assert!(config["mcp_servers"].is_table());
    }
    let environment = std::fs::read_to_string(&prepared.environment).unwrap();
    assert!(environment.contains("Bearer private-test-token"));
    assert_eq!(
        std::fs::metadata(&prepared.environment)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
}

#[test]
fn unsupported_transports_are_rejected() {
    let root = tempfile::tempdir().unwrap();
    assert!(
        codex(
            root.path(),
            &servers(
                json!([{"name":"old", "type":"sse", "url":"https://example.com/sse", "headers":[]}])
            )
        )
        .is_err()
    );
    assert!(
        codex(
            root.path(),
            &servers(json!([{"name":"local", "command":"example", "args":[], "env":[]}]))
        )
        .is_err()
    );
}

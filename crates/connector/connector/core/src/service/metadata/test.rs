use crate::model::Error;
use crate::service::testing::Harness;

#[test]
fn each_host_gets_its_own_document_byte_for_byte() {
    let h = Harness::new();
    for host in ["connect.example.com", "connect-old.example.com"] {
        let doc = h.service.client_metadata_document(host).unwrap();
        let expected = format!(
            concat!(
                r#"{{"client_id":"https://{host}/v1/oauth/client-metadata.json","#,
                r#""client_name":"Macro Connect","grant_types":["authorization_code","refresh_token"],"#,
                r#""redirect_uris":["https://{host}/v1/oauth/callback"],"response_types":["code"],"#,
                r#""token_endpoint_auth_method":"none"}}"#
            ),
            host = host
        );
        assert_eq!(String::from_utf8_lossy(&doc), expected);
    }
}

#[test]
fn other_hosts_are_not_found() {
    let h = Harness::new();
    for host in [
        "evil.example",
        "connect.example.com.evil.example",
        "",
        "example.com",
    ] {
        assert_eq!(
            h.service.client_metadata_document(host),
            Err(Error::NotFound),
            "{host}"
        );
    }
}

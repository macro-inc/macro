use crate::model::Error;
use crate::service::testing::Harness;

const PARTITION: &str = "0123456789abcdef0123456789abcdef";

fn document(client_id: &str, host: &str) -> String {
    format!(
        concat!(
            r#"{{"client_id":"{client_id}","#,
            r#""client_name":"Macro Connect","grant_types":["authorization_code","refresh_token"],"#,
            r#""redirect_uris":["https://{host}/v1/oauth/callback"],"response_types":["code"],"#,
            r#""token_endpoint_auth_method":"none"}}"#
        ),
        client_id = client_id,
        host = host
    )
}

fn with_partition() -> Harness {
    let mut h = Harness::new();
    h.service.config.cimd_partitions = vec![PARTITION.to_owned()];
    h
}

#[test]
fn each_host_gets_its_own_document_byte_for_byte() {
    let h = Harness::new();
    for host in ["connect.example.com", "connect-old.example.com"] {
        let doc = h.service.client_metadata_document(host, None).unwrap();
        let id = format!("https://{host}/v1/oauth/client-metadata.json");
        assert_eq!(String::from_utf8_lossy(&doc), document(&id, host));
    }
}

#[test]
fn a_served_partition_is_named_by_its_own_url_with_the_shared_callback() {
    let h = with_partition();
    for host in ["connect.example.com", "connect-old.example.com"] {
        let doc = h
            .service
            .client_metadata_document(host, Some(PARTITION))
            .unwrap();
        let id = format!("https://{host}/v1/oauth/clients/{PARTITION}/client-metadata.json");
        assert_eq!(String::from_utf8_lossy(&doc), document(&id, host));
    }
}

#[test]
fn an_unserved_partition_is_not_found() {
    let h = with_partition();
    for p in [
        "ffffffffffffffffffffffffffffffff",
        "",
        "../client-metadata.json",
    ] {
        assert_eq!(
            h.service
                .client_metadata_document("connect.example.com", Some(p)),
            Err(Error::NotFound),
            "{p:?}"
        );
    }
    assert_eq!(
        Harness::new()
            .service
            .client_metadata_document("connect.example.com", Some(PARTITION)),
        Err(Error::NotFound),
        "no partitions by default"
    );
}

#[test]
fn other_hosts_are_not_found() {
    let h = with_partition();
    for host in [
        "evil.example",
        "connect.example.com.evil.example",
        "",
        "example.com",
    ] {
        assert_eq!(
            h.service.client_metadata_document(host, None),
            Err(Error::NotFound),
            "{host}"
        );
        assert_eq!(
            h.service.client_metadata_document(host, Some(PARTITION)),
            Err(Error::NotFound),
            "{host}"
        );
    }
}

#[test]
fn an_origin_with_a_port_is_served_by_host_and_port() {
    let mut h = Harness::new();
    h.service.config.public_origin = url::Url::parse("https://connect.example.com:8443").unwrap();
    let doc = h
        .service
        .client_metadata_document("connect.example.com:8443", None)
        .unwrap();
    let id = "https://connect.example.com:8443/v1/oauth/client-metadata.json";
    assert_eq!(
        String::from_utf8_lossy(&doc),
        document(id, "connect.example.com:8443")
    );
    assert_eq!(
        h.service
            .client_metadata_document("connect.example.com", None),
        Err(Error::NotFound)
    );
}

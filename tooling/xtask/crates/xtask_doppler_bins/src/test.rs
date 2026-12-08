use super::*;

#[test]
fn bootstrap_defers_only_pending_services_and_activation_validates_them() {
    let graph = build_graph(true).unwrap();
    let root = graph.workspace().root();
    let mut services: ServicesConfig = serde_json::from_value(serde_json::json!({
        "services": {
            "contacts-service": {
                "bootstrap_pending": "Domain and secrets not configured",
                "deploy_binaries": ["contacts_service"]
            }
        }
    }))
    .unwrap();
    let changed = [
        "services/contacts_service/src/config.rs",
        "services/agent_harness_service/src/config.rs",
    ]
    .map(|path| root.join(path).into_std_path_buf())
    .into_iter()
    .collect();

    let bins = config_bins(&graph, &changed, &services).unwrap();
    assert!(!bins.contains("contacts_service_doppler_config"));
    assert!(bins.contains("agent_harness_service_doppler_config"));

    services
        .services
        .get_mut("contacts-service")
        .unwrap()
        .bootstrap_pending = None;
    let inventory_only = BTreeSet::from([root.join(SERVICES_CONFIG).into_std_path_buf()]);
    let bins = config_bins(&graph, &inventory_only, &services).unwrap();
    assert!(bins.contains("contacts_service_doppler_config"));
    assert!(bins.contains("agent_harness_service_doppler_config"));
    assert!(
        config_bins(&graph, &BTreeSet::new(), &services)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn nested_feature_configs_validate_the_shared_harness_project() {
    let graph = build_graph(true).unwrap();
    let root = graph.workspace().root();
    let services: ServicesConfig = serde_json::from_str("{\"services\":{}}").unwrap();
    for config in ["cognition", "preview", "scheduling"] {
        let changed = BTreeSet::from([root
            .join(format!(
                "services/agent_harness_service/src/{config}/config.rs"
            ))
            .into_std_path_buf()]);
        assert_eq!(
            config_bins(&graph, &changed, &services).unwrap(),
            BTreeSet::from(["agent_harness_service_doppler_config".to_owned()])
        );
    }
}

#[test]
fn rpc_credentials_check_identity_chain_expiry_and_private_key() {
    use rcgen::{
        BasicConstraints, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
        SanType,
    };
    use rustls::pki_types::UnixTime;
    use std::time::Duration;

    let mut ca_params = CertificateParams::default();
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let ca_key = KeyPair::generate().unwrap();
    let ca = ca_params.self_signed(&ca_key).unwrap().pem();
    let issuer = Issuer::new(ca_params, ca_key);

    let identity = "spiffe://macro.com/dev/authentication-service";
    let key = KeyPair::generate().unwrap();
    let mut params = CertificateParams::default();
    params
        .subject_alt_names
        .push(SanType::URI(identity.try_into().unwrap()));
    params.extended_key_usages = vec![
        ExtendedKeyUsagePurpose::ClientAuth,
        ExtendedKeyUsagePurpose::ServerAuth,
    ];
    params.not_before = rcgen::date_time_ymd(2030, 1, 1);
    params.not_after = rcgen::date_time_ymd(2030, 3, 1);
    let cert = params.signed_by(&key, &issuer).unwrap().pem();
    let key = key.serialize_pem();
    let at = |day| {
        let timestamp = rcgen::date_time_ymd(2030, 1, day).unix_timestamp();
        UnixTime::since_unix_epoch(Duration::from_secs(u64::try_from(timestamp).unwrap()))
    };

    assert!(rpc::validate_certificate(&cert, &key, &ca, identity, at(1)).is_ok());
    assert!(
        rpc::validate_certificate(
            &cert,
            &key,
            &ca,
            "spiffe://macro.com/prd/authentication-service",
            at(1)
        )
        .unwrap_err()
        .to_string()
        .contains("URI SAN")
    );
    assert!(
        rpc::validate_certificate(&cert, &key, &ca, identity, at(30))
            .unwrap_err()
            .to_string()
            .contains("expires within 30 days")
    );
    let other_key = KeyPair::generate().unwrap();
    let mut other_ca = CertificateParams::default();
    other_ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let other_ca = other_ca.self_signed(&other_key).unwrap().pem();
    assert!(
        rpc::validate_certificate(&cert, &key, &other_ca, identity, at(1))
            .unwrap_err()
            .to_string()
            .contains("certificate chain")
    );
    assert!(
        rpc::validate_certificate(&cert, &other_key.serialize_pem(), &ca, identity, at(1))
            .unwrap_err()
            .to_string()
            .contains("private key")
    );
    let malformed_secret = "SENSITIVE_PRIVATE_KEY_PAYLOAD";
    let malformed_key = format!(
        "-----BEGIN {malformed_secret}-----\nnot-valid-base64!\n-----END {malformed_secret}-----\n"
    );
    let malformed_error =
        rpc::validate_certificate(&cert, &malformed_key, &ca, identity, at(1)).unwrap_err();
    let malformed_debug = format!("{malformed_error:?}");
    assert!(malformed_debug.contains("invalid RPC private key PEM"));
    assert!(!malformed_debug.contains(malformed_secret));
}

use super::*;

/// The PEM label of an unencrypted PKCS#8 key, split so the source holds no
/// key header.
const PEM_KEY_LABEL: &str = concat!("BEGIN ", "PRIVATE KEY");

fn openssl(args: &[&str], certificate: &Path) -> std::process::Output {
    Command::new("openssl")
        .args(args)
        .arg(certificate)
        .output()
        .unwrap()
}

#[test]
fn every_service_gets_a_leaf_of_the_local_ca_naming_it_for_both_ends() {
    let dir = tempfile::tempdir().unwrap();
    let ca_before = std::fs::read(proxy::ca_pem()).unwrap();
    let issued = issue_into(dir.path()).unwrap();
    assert_eq!(
        issued.keys().copied().collect::<Vec<_>>(),
        RpcService::ALL.to_vec()
    );
    for (service, credentials) in &issued {
        assert_eq!(credentials.ca_bundle.as_bytes(), ca_before.as_slice());
        assert!(
            credentials
                .private_key
                .contains(&format!("{PEM_KEY_LABEL}-----"))
        );
        let certificate = dir.path().join(service.name()).join("certificate.pem");
        assert_eq!(
            std::fs::read_to_string(&certificate).unwrap(),
            credentials.certificate
        );
        let ca = proxy::ca_pem();
        let ca = ca.to_str().unwrap();
        for purpose in ["sslserver", "sslclient"] {
            let verified = openssl(
                &["verify", "-CAfile", ca, "-purpose", purpose],
                &certificate,
            );
            assert!(
                verified.status.success(),
                "{} {purpose}: {}",
                service.name(),
                String::from_utf8_lossy(&verified.stderr)
            );
        }
        let names = openssl(
            &["x509", "-noout", "-ext", "subjectAltName", "-in"],
            &certificate,
        );
        let names = String::from_utf8(names.stdout).unwrap();
        let uris: Vec<&str> = names
            .lines()
            .flat_map(|line| line.split(", "))
            .filter_map(|name| name.trim().strip_prefix("URI:"))
            .collect();
        assert_eq!(
            uris,
            [format!("spiffe://macro.com/local/{}", service.name())],
            "{names}"
        );
    }
    assert_eq!(std::fs::read(proxy::ca_pem()).unwrap(), ca_before);
}

#[test]
fn the_email_workers_run_as_the_email_service_and_other_containers_as_none() {
    for (container, service) in [
        ("authentication-service", Some(RpcService::Authentication)),
        ("email_service", Some(RpcService::Email)),
        ("email_pubsub_workers", Some(RpcService::Email)),
        ("calendar_service", Some(RpcService::Calendar)),
        (
            "document_storage_service",
            Some(RpcService::DocumentStorage),
        ),
        ("agent_harness_service", Some(RpcService::AgentHarness)),
        (
            "search_processing_service",
            Some(RpcService::SearchProcessing),
        ),
        ("slack_import_worker", Some(RpcService::SlackImportWorker)),
        ("code-execution-service", Some(RpcService::CodeExecution)),
        ("contacts_service", None),
    ] {
        assert_eq!(RpcService::of_container(container), service, "{container}");
    }
}

#[test]
fn every_rpc_service_names_a_container_of_the_local_stack() {
    let containers: Vec<&str> =
        super::super::inventory::services_for_mode(super::super::Mode::Local)
            .map(|service| service.compose_name)
            .chain(std::iter::once(SLACK_IMPORT_WORKER_CONTAINER))
            .collect();
    for service in RpcService::ALL {
        assert!(
            containers
                .iter()
                .any(|container| RpcService::of_container(container) == Some(service)),
            "{} runs in no local container",
            service.name()
        );
    }
}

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

struct TempWorkspaceDir {
    path: PathBuf,
}

impl TempWorkspaceDir {
    fn new(label: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};

        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "xtask_doppler_bins_{label}_{}_{}",
            std::process::id(),
            id
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn write(&self, rel: &str, contents: &str) {
        let full = self.path.join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(full, contents).unwrap();
    }
}

impl Drop for TempWorkspaceDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Build a small synthetic `guppy::PackageGraph` from `cargo metadata` JSON
/// with:
/// - `app_service -> shared_outbound -> billing_rpc` (unconditional transitive dep)
/// - `feature_off_service -> optional_outbound` (without `rpc` feature -> `billing_rpc` disabled)
/// - `feature_on_service -> optional_outbound[rpc] -> billing_rpc` (feature-enabled transitive dep)
/// - `safe_service -> macro_rpc + firecracker_host_rpc` (excluded RPC crates)
/// - `dev_only_service -> billing_rpc` (dev-dependency only)
/// - `disabled_service` / `pending_service` -> `shared_outbound -> billing_rpc`
fn synthetic_graph(root: &Path) -> PackageGraph {
    let root_str = root.to_str().unwrap();
    let pkg = |name: &str,
               rel_dir: &str,
               bin: Option<&str>,
               deps: &[(&str, Option<&str>, bool, &[&str])],
               features: serde_json::Value|
     -> serde_json::Value {
        let manifest = format!("{root_str}/{rel_dir}/Cargo.toml");
        let id = format!("path+file://{root_str}/{rel_dir}#{name}@0.1.0");
        let mut targets = Vec::new();
        if let Some(bin_name) = bin {
            targets.push(serde_json::json!({
                "kind": ["bin"],
                "crate_types": ["bin"],
                "name": bin_name,
                "src_path": format!("{root_str}/{rel_dir}/src/main.rs"),
                "edition": "2024",
                "doc": true,
                "doctest": false,
                "test": true
            }));
        } else {
            targets.push(serde_json::json!({
                "kind": ["lib"],
                "crate_types": ["lib"],
                "name": name,
                "src_path": format!("{root_str}/{rel_dir}/src/lib.rs"),
                "edition": "2024",
                "doc": true,
                "doctest": true,
                "test": true
            }));
        }
        let dependencies: Vec<serde_json::Value> = deps
            .iter()
            .map(|(dep_name, kind, optional, dep_features)| {
                serde_json::json!({
                    "name": dep_name,
                    "source": null,
                    "req": "*",
                    "kind": kind,
                    "rename": null,
                    "optional": optional,
                    "uses_default_features": true,
                    "features": dep_features,
                    "target": null
                })
            })
            .collect();
        serde_json::json!({
            "name": name,
            "version": "0.1.0",
            "id": id,
            "license": null,
            "license_file": null,
            "description": null,
            "source": null,
            "dependencies": dependencies,
            "targets": targets,
            "features": features,
            "manifest_path": manifest,
            "metadata": null,
            "publish": null,
            "authors": [],
            "categories": [],
            "keywords": [],
            "readme": null,
            "repository": null,
            "homepage": null,
            "documentation": null,
            "edition": "2024",
            "links": null,
            "default_run": null,
            "rust_version": null
        })
    };

    let pkg_id =
        |name: &str, rel_dir: &str| format!("path+file://{root_str}/{rel_dir}#{name}@0.1.0");
    let resolve_dep = |name: &str, rel_dir: &str, kind: Option<&str>| {
        serde_json::json!({
            "name": name,
            "pkg": pkg_id(name, rel_dir),
            "dep_kinds": [{ "kind": kind, "target": null }]
        })
    };
    let no_features = || serde_json::json!({});

    let metadata = serde_json::json!({
        "packages": [
            pkg("app_service", "services/app_service", Some("app_service"), &[("shared_outbound", None, false, &[])], no_features()),
            pkg("feature_off_service", "services/feature_off_service", Some("feature_off_service"), &[("optional_outbound", None, false, &[])], no_features()),
            pkg("feature_on_service", "services/feature_on_service", Some("feature_on_service"), &[("optional_outbound", None, false, &["rpc"])], no_features()),
            pkg("safe_service", "services/safe_service", Some("safe_service"), &[("macro_rpc", None, false, &[]), ("firecracker_host_rpc", None, false, &[])], no_features()),
            pkg("dev_only_service", "services/dev_only_service", Some("dev_only_service"), &[("billing_rpc", Some("dev"), false, &[])], no_features()),
            pkg("disabled_service", "services/disabled_service", Some("disabled_service"), &[("shared_outbound", None, false, &[])], no_features()),
            pkg("pending_service", "services/pending_service", Some("pending_service"), &[("shared_outbound", None, false, &[])], no_features()),
            pkg("unrelated_service", "services/unrelated_service", Some("unrelated_service"), &[], no_features()),
            pkg("shared_outbound", "crates/shared_outbound", None, &[("billing_rpc", None, false, &[])], no_features()),
            pkg("optional_outbound", "crates/optional_outbound", None, &[("billing_rpc", None, true, &[])], serde_json::json!({ "rpc": ["dep:billing_rpc"] })),
            pkg("billing_rpc", "crates/billing_rpc", None, &[("macro_rpc", None, false, &[])], no_features()),
            pkg("macro_rpc", "crates/macro_rpc", None, &[], no_features()),
            pkg("firecracker_host_rpc", "crates/firecracker_host_rpc", None, &[], no_features())
        ],
        "workspace_members": [
            pkg_id("app_service", "services/app_service"),
            pkg_id("feature_off_service", "services/feature_off_service"),
            pkg_id("feature_on_service", "services/feature_on_service"),
            pkg_id("safe_service", "services/safe_service"),
            pkg_id("dev_only_service", "services/dev_only_service"),
            pkg_id("disabled_service", "services/disabled_service"),
            pkg_id("pending_service", "services/pending_service"),
            pkg_id("unrelated_service", "services/unrelated_service"),
            pkg_id("shared_outbound", "crates/shared_outbound"),
            pkg_id("optional_outbound", "crates/optional_outbound"),
            pkg_id("billing_rpc", "crates/billing_rpc"),
            pkg_id("macro_rpc", "crates/macro_rpc"),
            pkg_id("firecracker_host_rpc", "crates/firecracker_host_rpc")
        ],
        "resolve": {
            "nodes": [
                {
                    "id": pkg_id("app_service", "services/app_service"),
                    "dependencies": [pkg_id("shared_outbound", "crates/shared_outbound")],
                    "deps": [resolve_dep("shared_outbound", "crates/shared_outbound", None)],
                    "features": []
                },
                {
                    "id": pkg_id("feature_off_service", "services/feature_off_service"),
                    "dependencies": [pkg_id("optional_outbound", "crates/optional_outbound")],
                    "deps": [resolve_dep("optional_outbound", "crates/optional_outbound", None)],
                    "features": []
                },
                {
                    "id": pkg_id("feature_on_service", "services/feature_on_service"),
                    "dependencies": [pkg_id("optional_outbound", "crates/optional_outbound")],
                    "deps": [resolve_dep("optional_outbound", "crates/optional_outbound", None)],
                    "features": []
                },
                {
                    "id": pkg_id("safe_service", "services/safe_service"),
                    "dependencies": [
                        pkg_id("macro_rpc", "crates/macro_rpc"),
                        pkg_id("firecracker_host_rpc", "crates/firecracker_host_rpc")
                    ],
                    "deps": [
                        resolve_dep("macro_rpc", "crates/macro_rpc", None),
                        resolve_dep("firecracker_host_rpc", "crates/firecracker_host_rpc", None)
                    ],
                    "features": []
                },
                {
                    "id": pkg_id("dev_only_service", "services/dev_only_service"),
                    "dependencies": [pkg_id("billing_rpc", "crates/billing_rpc")],
                    "deps": [resolve_dep("billing_rpc", "crates/billing_rpc", Some("dev"))],
                    "features": []
                },
                {
                    "id": pkg_id("disabled_service", "services/disabled_service"),
                    "dependencies": [pkg_id("shared_outbound", "crates/shared_outbound")],
                    "deps": [resolve_dep("shared_outbound", "crates/shared_outbound", None)],
                    "features": []
                },
                {
                    "id": pkg_id("pending_service", "services/pending_service"),
                    "dependencies": [pkg_id("shared_outbound", "crates/shared_outbound")],
                    "deps": [resolve_dep("shared_outbound", "crates/shared_outbound", None)],
                    "features": []
                },
                {
                    "id": pkg_id("unrelated_service", "services/unrelated_service"),
                    "dependencies": [],
                    "deps": [],
                    "features": []
                },
                {
                    "id": pkg_id("shared_outbound", "crates/shared_outbound"),
                    "dependencies": [pkg_id("billing_rpc", "crates/billing_rpc")],
                    "deps": [resolve_dep("billing_rpc", "crates/billing_rpc", None)],
                    "features": []
                },
                {
                    "id": pkg_id("optional_outbound", "crates/optional_outbound"),
                    "dependencies": [pkg_id("billing_rpc", "crates/billing_rpc")],
                    "deps": [resolve_dep("billing_rpc", "crates/billing_rpc", None)],
                    "features": ["rpc"]
                },
                {
                    "id": pkg_id("billing_rpc", "crates/billing_rpc"),
                    "dependencies": [pkg_id("macro_rpc", "crates/macro_rpc")],
                    "deps": [resolve_dep("macro_rpc", "crates/macro_rpc", None)],
                    "features": []
                },
                {
                    "id": pkg_id("macro_rpc", "crates/macro_rpc"),
                    "dependencies": [],
                    "deps": [],
                    "features": []
                },
                {
                    "id": pkg_id("firecracker_host_rpc", "crates/firecracker_host_rpc"),
                    "dependencies": [],
                    "deps": [],
                    "features": []
                }
            ],
            "root": null
        },
        "target_directory": format!("{root_str}/target"),
        "version": 1,
        "workspace_root": root_str,
        "metadata": null
    });

    PackageGraph::from_json(metadata.to_string()).unwrap()
}

#[test]
fn declared_internal_rpc_binaries_exist_in_inventory() {
    let graph = build_graph(true).unwrap();
    let services = read_services(&graph).unwrap();
    rpc::validate_inventory_declarations(&graph, &services).unwrap();

    let active_declarations: BTreeMap<String, String> = services
        .services
        .values()
        .filter(|service| service.is_active())
        .flat_map(|service| service.internal_rpc.iter())
        .map(|owner| (owner.identity.clone(), owner.doppler_project.clone()))
        .collect();
    assert_eq!(
        active_declarations,
        BTreeMap::from([
            (
                "agent-harness-service".to_owned(),
                "agent-harness-service".to_owned(),
            ),
            (
                "authentication-service".to_owned(),
                "authentication-service".to_owned(),
            ),
            ("calendar-service".to_owned(), "calendar-service".to_owned()),
            (
                "code-execution-service".to_owned(),
                "code-execution-service".to_owned(),
            ),
            (
                "document-storage-service".to_owned(),
                "cloud-storage-service".to_owned(),
            ),
            ("email-service".to_owned(), "email-service".to_owned()),
            (
                "search-processing-service".to_owned(),
                "search-processing-service".to_owned(),
            ),
            (
                "slack-import-worker".to_owned(),
                "slack-import-worker".to_owned(),
            ),
        ])
    );
}

#[test]
fn every_binary_loading_internal_rpc_credentials_is_declared() {
    let graph = build_graph(true).unwrap();
    let services = read_services(&graph).unwrap();
    rpc::validate_internal_rpc_credentials_usage(&graph, &services).unwrap();
}

#[test]
fn every_transitive_rpc_crate_caller_is_declared() {
    let graph = build_graph(true).unwrap();
    let services = read_services(&graph).unwrap();
    rpc::validate_transitive_rpc_crate_callers(&graph, &services).unwrap();
}

#[test]
fn inventory_validation_rejects_unknown_binaries_and_duplicate_identities() {
    let dir = TempWorkspaceDir::new("inventory_negative");
    let graph = synthetic_graph(&dir.path);

    let unknown_binary: ServicesConfig = serde_json::from_value(serde_json::json!({
        "services": {
            "app-service": {
                "deploy_binaries": ["app_service"],
                "internal_rpc": [{
                    "identity": "app-service",
                    "doppler_project": "app-service",
                    "binaries": ["missing_bin"]
                }]
            }
        }
    }))
    .unwrap();
    let err = rpc::validate_inventory_declarations(&graph, &unknown_binary)
        .unwrap_err()
        .to_string();
    assert!(err.contains("missing_bin"), "{err}");

    let duplicate_identity: ServicesConfig = serde_json::from_value(serde_json::json!({
        "services": {
            "app-service": {
                "deploy_binaries": ["app_service"],
                "internal_rpc": [{
                    "identity": "shared-id",
                    "doppler_project": "app-service",
                    "binaries": ["app_service"]
                }]
            },
            "safe-service": {
                "deploy_binaries": ["safe_service"],
                "internal_rpc": [{
                    "identity": "shared-id",
                    "doppler_project": "safe-service",
                    "binaries": ["safe_service"]
                }]
            }
        }
    }))
    .unwrap();
    let err = rpc::validate_inventory_declarations(&graph, &duplicate_identity)
        .unwrap_err()
        .to_string();
    assert!(err.contains("duplicate internal_rpc identity"), "{err}");
    assert!(err.contains("shared-id"), "{err}");

    let empty_binaries: ServicesConfig = serde_json::from_value(serde_json::json!({
        "services": {
            "app-service": {
                "deploy_binaries": ["app_service"],
                "internal_rpc": [{
                    "identity": "app-service",
                    "doppler_project": "app-service",
                    "binaries": []
                }]
            }
        }
    }))
    .unwrap();
    let err = rpc::validate_inventory_declarations(&graph, &empty_binaries)
        .unwrap_err()
        .to_string();
    assert!(err.contains("at least one binary"), "{err}");

    let cross_service_duplicate_binary: ServicesConfig =
        serde_json::from_value(serde_json::json!({
            "services": {
                "service-a": {
                    "deploy_binaries": ["app_service"],
                    "internal_rpc": [{
                        "identity": "service-a",
                        "doppler_project": "service-a",
                        "binaries": ["app_service"]
                    }]
                },
                "service-b": {
                    "deploy_binaries": ["app_service"],
                    "internal_rpc": [{
                        "identity": "service-b",
                        "doppler_project": "service-b",
                        "binaries": ["app_service"]
                    }]
                }
            }
        }))
        .unwrap();
    let err = rpc::validate_inventory_declarations(&graph, &cross_service_duplicate_binary)
        .unwrap_err()
        .to_string();
    assert!(err.contains("multiple internal_rpc identities"), "{err}");
    assert!(err.contains("app_service"), "{err}");
}

#[test]
fn undeclared_transitive_rpc_crate_caller_fails_and_declaration_passes() {
    let dir = TempWorkspaceDir::new("transitive_rpc");
    let graph = synthetic_graph(&dir.path);

    let mut services: ServicesConfig = serde_json::from_value(serde_json::json!({
        "services": {
            "app-service": {
                "deploy_binaries": ["app_service"]
            },
            "feature-off-service": {
                "deploy_binaries": ["feature_off_service"]
            },
            "feature-on-service": {
                "deploy_binaries": ["feature_on_service"]
            },
            "safe-service": {
                "deploy_binaries": ["safe_service"]
            },
            "dev-only-service": {
                "deploy_binaries": ["dev_only_service"]
            },
            "disabled-service": {
                "deploy_enabled": false,
                "deploy_binaries": ["disabled_service"]
            },
            "pending-service": {
                "bootstrap_pending": "awaiting Doppler setup",
                "deploy_binaries": ["pending_service"]
            }
        }
    }))
    .unwrap();

    // `app_service` reaches `billing_rpc` transitively via `shared_outbound`, and
    // `feature_on_service` enables `optional_outbound/rpc`. `feature_off_service`
    // pulls in `optional_outbound` without enabling `rpc`, so it is exempt.
    let err = rpc::validate_transitive_rpc_crate_callers(&graph, &services)
        .unwrap_err()
        .to_string();
    assert!(err.contains("app_service"), "{err}");
    assert!(err.contains("feature_on_service"), "{err}");
    assert!(err.contains("billing_rpc"), "{err}");
    assert!(!err.contains("feature_off_service"), "{err}");
    assert!(!err.contains("safe_service"), "{err}");
    assert!(!err.contains("dev_only_service"), "{err}");
    assert!(!err.contains("disabled_service"), "{err}");
    assert!(!err.contains("pending_service"), "{err}");

    // Declaring `app_service` and `feature_on_service` under `internal_rpc` satisfies the gate.
    services
        .services
        .get_mut("app-service")
        .unwrap()
        .internal_rpc
        .push(InternalRpcOwner {
            identity: "app-service".to_owned(),
            doppler_project: "app-service".to_owned(),
            binaries: vec!["app_service".to_owned()],
        });
    services
        .services
        .get_mut("feature-on-service")
        .unwrap()
        .internal_rpc
        .push(InternalRpcOwner {
            identity: "feature-on-service".to_owned(),
            doppler_project: "feature-on-service".to_owned(),
            binaries: vec!["feature_on_service".to_owned()],
        });
    rpc::check_ownership(&graph, &services).unwrap();
}

#[test]
fn undeclared_internal_rpc_credentials_load_fails_and_ignores_tests() {
    let dir = TempWorkspaceDir::new("credentials_scan");
    let graph = synthetic_graph(&dir.path);

    // Only test files, #[cfg(test)] blocks, comments, and strings mention InternalRpcCredentials.
    dir.write(
        "services/safe_service/src/main.rs",
        r##"
            // InternalRpcCredentials::load() in a line comment
            /* Nested /* block */ InternalRpcCredentials::load() */
            const DOC: &str = "InternalRpcCredentials::load()";
            const RAW: &str = r#"InternalRpcCredentials::load()"#;

            #[cfg(test)]
            mod tests {
                fn helper() -> [u8; 4] {
                    let _ = InternalRpcCredentials::load();
                    [0; 4]
                }
            }

            #[cfg(all(test, feature = "extra"))]
            fn test_only() {
                let _ = InternalRpcCredentials::load();
            }

            fn main() {}
        "##,
    );
    dir.write(
        "services/safe_service/src/test.rs",
        "fn t() { let _ = InternalRpcCredentials::load(); }\n",
    );
    dir.write(
        "services/safe_service/src/tests/fixture.rs",
        "fn t() { let _ = InternalRpcCredentials::load(); }\n",
    );

    // Production code after a #[cfg(test)] block loads InternalRpcCredentials.
    dir.write(
        "services/app_service/src/main.rs",
        r#"
            #[cfg(test)]
            mod tests {
                fn ignored() {}
            }

            #[cfg(not(test))]
            fn load_creds() {
                let _ = macro_rpc::tls::InternalRpcCredentials::load();
            }

            fn main() { load_creds(); }
        "#,
    );

    // Inactive services with production loads are skipped.
    dir.write(
        "services/disabled_service/src/main.rs",
        "fn main() { let _ = InternalRpcCredentials::load(); }\n",
    );
    dir.write(
        "services/pending_service/src/main.rs",
        "fn main() { let _ = InternalRpcCredentials::load(); }\n",
    );

    let mut services: ServicesConfig = serde_json::from_value(serde_json::json!({
        "services": {
            "safe-service": {
                "deploy_binaries": ["safe_service"]
            },
            "app-service": {
                "deploy_binaries": ["app_service"]
            },
            "disabled-service": {
                "deploy_enabled": false,
                "deploy_binaries": ["disabled_service"]
            },
            "pending-service": {
                "bootstrap_pending": "awaiting Doppler setup",
                "deploy_binaries": ["pending_service"]
            }
        }
    }))
    .unwrap();

    let err = rpc::validate_internal_rpc_credentials_usage(&graph, &services)
        .unwrap_err()
        .to_string();
    assert!(err.contains("app_service"), "{err}");
    assert!(!err.contains("safe_service"), "{err}");
    assert!(!err.contains("disabled_service"), "{err}");
    assert!(!err.contains("pending_service"), "{err}");

    // `check_ownership` catches undeclared credential usage as well as transitive deps.
    let err = rpc::check_ownership(&graph, &services)
        .unwrap_err()
        .to_string();
    assert!(err.contains("app_service"), "{err}");

    services
        .services
        .get_mut("app-service")
        .unwrap()
        .internal_rpc
        .push(InternalRpcOwner {
            identity: "app-service".to_owned(),
            doppler_project: "app-service".to_owned(),
            binaries: vec!["app_service".to_owned()],
        });
    rpc::validate_internal_rpc_credentials_usage(&graph, &services).unwrap();
}

#[test]
fn cfg_test_on_fields_params_and_arms_does_not_hide_production_credential_loads() {
    let cases = [
        (
            "struct_field",
            r#"
                struct Config {
                    #[cfg(test)]
                    override_addr: Option<String>,
                    marker: (),
                }

                fn main() {
                    let _ = macro_rpc::tls::InternalRpcCredentials::load();
                }
            "#,
        ),
        (
            "fn_param",
            r#"
                fn init(#[cfg(test)] _fake: bool) {
                    let _ = macro_rpc::tls::InternalRpcCredentials::load();
                }

                fn main() {}
            "#,
        ),
        (
            "match_arm",
            r#"
                fn init(flag: bool) {
                    match flag {
                        #[cfg(test)]
                        true => {}
                        _ => {
                            let _ = macro_rpc::tls::InternalRpcCredentials::load();
                        }
                    }
                }

                fn main() {}
            "#,
        ),
        (
            "struct_literal_field",
            r#"
                struct Pair {
                    #[cfg(test)]
                    a: u8,
                    b: (),
                }

                fn init() {
                    let _p = Pair {
                        #[cfg(test)]
                        a: 1,
                        b: {
                            let _ = macro_rpc::tls::InternalRpcCredentials::load();
                        },
                    };
                }

                fn main() {}
            "#,
        ),
    ];

    for (label, source) in cases {
        let dir = TempWorkspaceDir::new(&format!("cfg_test_{label}"));
        let graph = synthetic_graph(&dir.path);
        dir.write("services/unrelated_service/src/main.rs", source);

        let services: ServicesConfig = serde_json::from_value(serde_json::json!({
            "services": {
                "unrelated-service": {
                    "deploy_binaries": ["unrelated_service"]
                }
            }
        }))
        .unwrap();

        let err = rpc::validate_internal_rpc_credentials_usage(&graph, &services)
            .expect_err(&format!("{label}: expected undeclared load to be detected"))
            .to_string();
        assert!(
            err.contains("unrelated_service"),
            "{label}: unexpected error: {err}"
        );
    }

    // Confirm a `#[cfg(test)]`-only field/param/arm referencing `InternalRpcCredentials`
    // is still properly ignored when production code does not reference it.
    let dir = TempWorkspaceDir::new("cfg_test_only_ignored");
    let graph = synthetic_graph(&dir.path);
    dir.write(
        "services/unrelated_service/src/main.rs",
        r#"
            struct Config {
                #[cfg(test)]
                creds: Option<InternalRpcCredentials>,
                ok: bool,
            }

            fn init(#[cfg(test)] _c: InternalRpcCredentials) {
                match true {
                    #[cfg(test)]
                    true => { let _ = InternalRpcCredentials::load(); }
                    _ => {}
                }
            }

            fn main() {}
        "#,
    );
    let services: ServicesConfig = serde_json::from_value(serde_json::json!({
        "services": {
            "unrelated-service": {
                "deploy_binaries": ["unrelated_service"]
            }
        }
    }))
    .unwrap();
    rpc::validate_internal_rpc_credentials_usage(&graph, &services).unwrap();
}

#[test]
fn rpc_services_scopes_incrementally_across_binaries_and_transitive_deps() {
    let dir = TempWorkspaceDir::new("incremental_scope");
    let graph = synthetic_graph(&dir.path);

    // `safe_service` has no `*_rpc` dependency (only `macro_rpc` + `firecracker_host_rpc`),
    // but loads `InternalRpcCredentials` directly in non-test code.
    dir.write(
        "services/safe_service/src/main.rs",
        "fn main() { let _ = macro_rpc::tls::InternalRpcCredentials::load(); }\n",
    );
    // `unrelated_service` is pre-declared before it loads credentials or depends on `*_rpc`.
    dir.write("services/unrelated_service/src/main.rs", "fn main() {}\n");

    let services: ServicesConfig = serde_json::from_value(serde_json::json!({
        "services": {
            "app-service": {
                "deploy_binaries": ["app_service"],
                "internal_rpc": [{
                    "identity": "app-service",
                    "doppler_project": "app-doppler",
                    "binaries": ["app_service"]
                }]
            },
            "creds-only-service": {
                "deploy_binaries": ["safe_service"],
                "internal_rpc": [{
                    "identity": "creds-only-service",
                    "doppler_project": "creds-only-doppler",
                    "binaries": ["safe_service"]
                }]
            },
            "predeclared-service": {
                "deploy_binaries": ["unrelated_service"],
                "internal_rpc": [{
                    "identity": "predeclared-service",
                    "doppler_project": "predeclared-doppler",
                    "binaries": ["unrelated_service"]
                }]
            },
            "disabled-service": {
                "deploy_enabled": false,
                "deploy_binaries": ["disabled_service"],
                "internal_rpc": [{
                    "identity": "disabled-service",
                    "doppler_project": "disabled-doppler",
                    "binaries": ["disabled_service"]
                }]
            },
            "pending-service": {
                "bootstrap_pending": "pending",
                "deploy_binaries": ["pending_service"],
                "internal_rpc": [{
                    "identity": "pending-service",
                    "doppler_project": "pending-doppler",
                    "binaries": ["pending_service"]
                }]
            }
        }
    }))
    .unwrap();

    // `check_all = true` validates active RPC-using owners (transitive `*_rpc` OR
    // `InternalRpcCredentials` usage) and skips pre-declared, disabled, and pending services.
    assert_eq!(
        rpc::rpc_services(&graph, &BTreeSet::new(), &services, true).unwrap(),
        BTreeMap::from([
            ("app-service".to_owned(), "app-doppler".to_owned()),
            (
                "creds-only-service".to_owned(),
                "creds-only-doppler".to_owned(),
            ),
        ])
    );

    // Changing a transitive workspace dependency (`billing_rpc`, two hops away) selects only `app-service`.
    let transitive_change = BTreeSet::from([dir.path.join("crates/billing_rpc/src/lib.rs")]);
    assert_eq!(
        rpc::rpc_services(&graph, &transitive_change, &services, false).unwrap(),
        BTreeMap::from([("app-service".to_owned(), "app-doppler".to_owned())])
    );

    // Changing the credentials-only service's source selects only `creds-only-service`.
    let creds_only_change = BTreeSet::from([dir.path.join("services/safe_service/src/main.rs")]);
    assert_eq!(
        rpc::rpc_services(&graph, &creds_only_change, &services, false).unwrap(),
        BTreeMap::from([(
            "creds-only-service".to_owned(),
            "creds-only-doppler".to_owned(),
        )])
    );

    // Changing an unrelated package selects nothing.
    let unrelated_change = BTreeSet::from([dir.path.join("services/dev_only_service/src/main.rs")]);
    assert!(
        rpc::rpc_services(&graph, &unrelated_change, &services, false)
            .unwrap()
            .is_empty()
    );

    // Multi-binary owner: changing any sibling binary under the same owner triggers validation.
    let multi_binary: ServicesConfig = serde_json::from_value(serde_json::json!({
        "services": {
            "multi-service": {
                "deploy_binaries": ["app_service", "unrelated_service"],
                "internal_rpc": [{
                    "identity": "multi-service",
                    "doppler_project": "multi-doppler",
                    "binaries": ["app_service", "unrelated_service"]
                }]
            }
        }
    }))
    .unwrap();
    let sibling_change = BTreeSet::from([dir.path.join("services/unrelated_service/src/main.rs")]);
    assert_eq!(
        rpc::rpc_services(&graph, &sibling_change, &multi_binary, false).unwrap(),
        BTreeMap::from([("multi-service".to_owned(), "multi-doppler".to_owned())])
    );
}

#[test]
fn a_project_the_platform_stacks_declare_passes_before_it_exists() {
    let graph = build_graph(true).unwrap();
    let root = graph.workspace().root().as_std_path();
    rpc::declared_by_platform_stacks(root, "code-execution-service", "code-execution-service")
        .unwrap();
    let undeclared =
        rpc::declared_by_platform_stacks(root, "no-such-service", "no-such-service").unwrap_err();
    assert!(
        undeclared
            .to_string()
            .contains("doppler-projects doesn't declare"),
        "{undeclared}"
    );
    let no_certificate =
        rpc::declared_by_platform_stacks(root, "convert-service", "convert-service").unwrap_err();
    assert!(
        no_certificate.to_string().contains("internal-pki issues"),
        "{no_certificate}"
    );
}

use super::*;

#[test]
fn edge_into_a_layer_not_in_may_depend_on_is_a_violation() {
    let config: LayerConfig = toml::from_str(
        r#"
        [[layer]]
        name = "types"
        paths = ["crates/types/**"]
        may_depend_on = ["types"]

        [[layer]]
        name = "domain"
        paths = ["crates/email/*"]
        may_depend_on = ["types", "domain"]
        "#,
    )
    .unwrap();
    let crates = vec![
        Crate {
            name: "bot_id".to_owned(),
            path: "crates/types/bot_id".to_owned(),
        },
        Crate {
            name: "email".to_owned(),
            path: "crates/email/email".to_owned(),
        },
    ];
    let edges = vec![
        Edge {
            from: "email".to_owned(),
            to: "bot_id".to_owned(),
            kind: EdgeKind::Normal,
        },
        Edge {
            from: "bot_id".to_owned(),
            to: "email".to_owned(),
            kind: EdgeKind::Normal,
        },
    ];

    let report = check(&config, &crates, &edges).unwrap();

    assert_eq!(
        report,
        Report {
            violations: vec![Violation {
                from: "bot_id".to_owned(),
                from_layer: "types".to_owned(),
                to: "email".to_owned(),
                to_layer: "domain".to_owned(),
                kind: EdgeKind::Normal,
            }],
            ..Report::default()
        }
    );
}

#[test]
fn single_star_does_not_match_nested_directories_and_literal_paths_match_exactly() {
    let config: LayerConfig = toml::from_str(
        r#"
        [[layer]]
        name = "types"
        paths = ["crates/types/*", "crates/types/identity/bot_id"]
        may_depend_on = ["types"]
        "#,
    )
    .unwrap();
    let crates = vec![
        Crate {
            name: "harness_id".to_owned(),
            path: "crates/types/harness_id".to_owned(),
        },
        Crate {
            name: "bot_id".to_owned(),
            path: "crates/types/identity/bot_id".to_owned(),
        },
        Crate {
            name: "nested".to_owned(),
            path: "crates/types/group/nested".to_owned(),
        },
        Crate {
            name: "bot_id_extra".to_owned(),
            path: "crates/types/identity/bot_id_extra".to_owned(),
        },
    ];

    let report = check(&config, &crates, &[]).unwrap();

    assert_eq!(
        report,
        Report {
            unassigned: vec!["bot_id_extra".to_owned(), "nested".to_owned()],
            ..Report::default()
        }
    );
}

#[test]
fn allow_entry_moves_a_violation_to_allowed_and_an_unused_one_is_stale() {
    let config: LayerConfig = toml::from_str(
        r#"
        [[layer]]
        name = "types"
        paths = ["crates/types/shared_types"]
        may_depend_on = ["types"]

        [[layer]]
        name = "domain"
        paths = ["crates/ai/agent_loop"]
        may_depend_on = ["types", "domain"]

        [[allow]]
        from = "shared_types"
        to = "agent_loop"
        reason = "chat message types; N1 moves them out"

        [[allow]]
        from = "shared_types"
        to = "email"
        reason = "removed since"
        "#,
    )
    .unwrap();
    let crates = vec![
        Crate {
            name: "shared_types".to_owned(),
            path: "crates/types/shared_types".to_owned(),
        },
        Crate {
            name: "agent_loop".to_owned(),
            path: "crates/ai/agent_loop".to_owned(),
        },
    ];
    let edges = vec![Edge {
        from: "shared_types".to_owned(),
        to: "agent_loop".to_owned(),
        kind: EdgeKind::Normal,
    }];

    let report = check(&config, &crates, &edges).unwrap();

    assert_eq!(
        report,
        Report {
            allowed: vec![Violation {
                from: "shared_types".to_owned(),
                from_layer: "types".to_owned(),
                to: "agent_loop".to_owned(),
                to_layer: "domain".to_owned(),
                kind: EdgeKind::Normal,
            }],
            stale_allows: vec![Allow {
                from: "shared_types".to_owned(),
                to: "email".to_owned(),
                reason: "removed since".to_owned(),
            }],
            ..Report::default()
        }
    );
}

#[test]
fn dev_edges_are_exempt_except_that_only_dev_edges_may_reach_a_dev_only_layer() {
    let config: LayerConfig = toml::from_str(
        r#"
        [[layer]]
        name = "types"
        paths = ["crates/types/identity/bot_id"]
        may_depend_on = ["types"]

        [[layer]]
        name = "domain"
        paths = ["crates/email/email"]
        may_depend_on = ["types", "domain", "testing"]

        [[layer]]
        name = "testing"
        paths = ["crates/testing/local_e2e_test_support"]
        may_depend_on = ["types", "domain", "testing"]
        dev_only = true
        "#,
    )
    .unwrap();
    let crates = vec![
        Crate {
            name: "bot_id".to_owned(),
            path: "crates/types/identity/bot_id".to_owned(),
        },
        Crate {
            name: "email".to_owned(),
            path: "crates/email/email".to_owned(),
        },
        Crate {
            name: "local_e2e_test_support".to_owned(),
            path: "crates/testing/local_e2e_test_support".to_owned(),
        },
    ];
    let edges = vec![
        Edge {
            from: "bot_id".to_owned(),
            to: "email".to_owned(),
            kind: EdgeKind::DevOnly,
        },
        Edge {
            from: "bot_id".to_owned(),
            to: "local_e2e_test_support".to_owned(),
            kind: EdgeKind::DevOnly,
        },
        Edge {
            from: "email".to_owned(),
            to: "local_e2e_test_support".to_owned(),
            kind: EdgeKind::Normal,
        },
    ];

    let report = check(&config, &crates, &edges).unwrap();

    assert_eq!(
        report,
        Report {
            violations: vec![Violation {
                from: "email".to_owned(),
                from_layer: "domain".to_owned(),
                to: "local_e2e_test_support".to_owned(),
                to_layer: "testing".to_owned(),
                kind: EdgeKind::Normal,
            }],
            ..Report::default()
        }
    );
}

#[test]
fn may_depend_on_packages_allows_one_crate_of_another_layer() {
    let config: LayerConfig = toml::from_str(
        r#"
        [[layer]]
        name = "client"
        paths = ["crates/clients/*"]
        may_depend_on = ["client"]
        may_depend_on_packages = ["agent_fold"]

        [[layer]]
        name = "domain"
        paths = ["crates/agents/*"]
        may_depend_on = ["client", "domain"]
        "#,
    )
    .unwrap();
    let crates = vec![
        Crate {
            name: "cache-core".to_owned(),
            path: "crates/clients/cache_core".to_owned(),
        },
        Crate {
            name: "agent_fold".to_owned(),
            path: "crates/agents/agent_fold".to_owned(),
        },
        Crate {
            name: "codex_fold".to_owned(),
            path: "crates/agents/codex_fold".to_owned(),
        },
    ];
    let edges = vec![
        Edge {
            from: "cache-core".to_owned(),
            to: "agent_fold".to_owned(),
            kind: EdgeKind::Normal,
        },
        Edge {
            from: "cache-core".to_owned(),
            to: "codex_fold".to_owned(),
            kind: EdgeKind::Normal,
        },
    ];

    let report = check(&config, &crates, &edges).unwrap();

    assert_eq!(
        report.violations,
        vec![Violation {
            from: "cache-core".to_owned(),
            from_layer: "client".to_owned(),
            to: "codex_fold".to_owned(),
            to_layer: "domain".to_owned(),
            kind: EdgeKind::Normal,
        }]
    );
}

#[test]
fn ignored_crates_and_edges_touching_them_are_skipped_and_unmatched_literal_paths_reported() {
    let config: LayerConfig = toml::from_str(
        r#"
        ignore = ["crates/workspace_hack"]

        [[layer]]
        name = "types"
        paths = ["crates/types/identity/bot_id", "crates/moved_away", "crates/types/**"]
        may_depend_on = ["types"]
        "#,
    )
    .unwrap();
    let crates = vec![
        Crate {
            name: "bot_id".to_owned(),
            path: "crates/types/identity/bot_id".to_owned(),
        },
        Crate {
            name: "workspace-hack".to_owned(),
            path: "crates/workspace_hack".to_owned(),
        },
    ];
    let edges = vec![Edge {
        from: "bot_id".to_owned(),
        to: "workspace-hack".to_owned(),
        kind: EdgeKind::Normal,
    }];

    let report = check(&config, &crates, &edges).unwrap();

    assert_eq!(
        report,
        Report {
            unmatched_paths: vec!["crates/moved_away".to_owned()],
            ..Report::default()
        }
    );
}

#[test]
fn a_crate_matched_by_two_layers_is_a_config_error() {
    let config: LayerConfig = toml::from_str(
        r#"
        [[layer]]
        name = "types"
        paths = ["crates/email/*"]
        may_depend_on = ["types"]

        [[layer]]
        name = "domain"
        paths = ["crates/email/email"]
        may_depend_on = ["types", "domain"]
        "#,
    )
    .unwrap();
    let crates = vec![Crate {
        name: "email".to_owned(),
        path: "crates/email/email".to_owned(),
    }];

    let error = check(&config, &crates, &[]).unwrap_err();

    assert_eq!(
        error.to_string(),
        "crate `email` (crates/email/email) is in two layers: `types` and `domain`"
    );
}

#[test]
fn may_depend_on_naming_an_unknown_layer_is_a_config_error() {
    let config: LayerConfig = toml::from_str(
        r#"
        [[layer]]
        name = "types"
        paths = ["crates/types/**"]
        may_depend_on = ["typos"]
        "#,
    )
    .unwrap();

    let error = check(&config, &[], &[]).unwrap_err();

    assert_eq!(
        error.to_string(),
        "layer `types` may_depend_on names unknown layer `typos`"
    );
}

#[test]
fn only_allowed_violations_keep_the_report_clean() {
    let violation = Violation {
        from: "shared_types".to_owned(),
        from_layer: "types".to_owned(),
        to: "agent_loop".to_owned(),
        to_layer: "domain".to_owned(),
        kind: EdgeKind::Normal,
    };
    let baselined = Report {
        allowed: vec![violation.clone()],
        ..Report::default()
    };
    assert!(baselined.is_clean());

    let failing = [
        Report {
            violations: vec![violation],
            ..Report::default()
        },
        Report {
            stale_allows: vec![Allow {
                from: "shared_types".to_owned(),
                to: "email".to_owned(),
                reason: "removed since".to_owned(),
            }],
            ..Report::default()
        },
        Report {
            unassigned: vec!["new_crate".to_owned()],
            ..Report::default()
        },
        Report {
            unmatched_paths: vec!["crates/types/gone".to_owned()],
            ..Report::default()
        },
        Report {
            forbidden: vec![Forbidden {
                krate: "teams_core".to_owned(),
                via: "teams_core".to_owned(),
                to: "sqlx".to_owned(),
                what: ForbiddenKind::Package,
            }],
            ..Report::default()
        },
    ];
    for report in failing {
        assert!(!report.is_clean(), "{report:?}");
    }
}

const SPLIT_LAYERS: &str = r#"
    [[layer]]
    name = "platform"
    paths = ["crates/platform/**"]
    may_depend_on = ["platform"]

    [[layer]]
    name = "domain"
    paths = ["crates/accounts/**", "crates/comms/**"]
    may_depend_on = ["platform", "domain", "core"]

    [[layer]]
    name = "core"
    paths = ["crates/*/*/core"]
    overrides = ["domain"]
    may_depend_on = ["platform", "domain", "core"]

    [layer.forbid]
    packages = ["sqlx", "aws-sdk-*"]
    features = { tokio = ["net", "fs"] }
    through = ["platform"]
    facades = true
"#;

fn krate(name: &str, path: &str) -> Crate {
    Crate {
        name: name.to_owned(),
        path: path.to_owned(),
    }
}

fn link(from: &str, to: &str, to_in_workspace: bool) -> ActiveLink {
    ActiveLink {
        from: from.to_owned(),
        to: to.to_owned(),
        to_in_workspace,
    }
}

fn split_crates() -> Vec<Crate> {
    vec![
        krate("teams", "crates/accounts/teams"),
        krate("teams_core", "crates/accounts/teams/core"),
        krate("contacts", "crates/comms/contacts"),
        krate("contacts_core", "crates/comms/contacts/core"),
        krate("kafka_util", "crates/platform/kafka_util"),
        krate("messages", "crates/comms/messages"),
    ]
}

#[test]
fn an_overriding_layer_takes_a_crate_both_layers_match() {
    let config: LayerConfig = toml::from_str(SPLIT_LAYERS).unwrap();
    let crates = split_crates();
    let edges = vec![Edge {
        from: "teams".to_owned(),
        to: "teams_core".to_owned(),
        kind: EdgeKind::Normal,
    }];

    let report = check(&config, &crates, &edges).unwrap();

    assert_eq!(report, Report::default());
    let (layer_of, _, _) = assign(&config, &crates).unwrap();
    assert_eq!(layer_of["teams_core"].name, "core");
    assert_eq!(layer_of["teams"].name, "domain");
}

#[test]
fn a_core_may_not_reach_forbidden_packages_or_features_or_a_facade() {
    let config: LayerConfig = toml::from_str(SPLIT_LAYERS).unwrap();
    let crates = split_crates();
    let reach = Reach {
        links: vec![
            // Direct.
            link("teams_core", "sqlx", false),
            // Through a platform crate, which is followed.
            link("teams_core", "kafka_util", true),
            link("kafka_util", "aws-sdk-sqs", false),
            link("kafka_util", "tokio", false),
            // A facade of a split family: use its core.
            link("teams_core", "contacts", true),
            link("teams_core", "contacts_core", true),
            // An unsplit domain crate is not followed.
            link("teams_core", "messages", true),
            link("messages", "sqlx", false),
            // Allowed external.
            link("teams_core", "serde", false),
        ],
        features: BTreeMap::from([
            (
                "tokio".to_owned(),
                BTreeSet::from(["sync".to_owned(), "net".to_owned()]),
            ),
            ("serde".to_owned(), BTreeSet::from(["derive".to_owned()])),
        ]),
    };
    let reaches = BTreeMap::from([("teams_core".to_owned(), reach)]);

    let forbidden = check_forbidden(&config, &crates, &reaches).unwrap();

    assert_eq!(
        forbidden,
        vec![
            Forbidden {
                krate: "teams_core".to_owned(),
                via: "kafka_util".to_owned(),
                to: "aws-sdk-sqs".to_owned(),
                what: ForbiddenKind::Package,
            },
            Forbidden {
                krate: "teams_core".to_owned(),
                via: "kafka_util".to_owned(),
                to: "tokio".to_owned(),
                what: ForbiddenKind::Features(vec!["net".to_owned()]),
            },
            Forbidden {
                krate: "teams_core".to_owned(),
                via: "teams_core".to_owned(),
                to: "contacts".to_owned(),
                what: ForbiddenKind::Facade {
                    core: "contacts_core".to_owned(),
                },
            },
            Forbidden {
                krate: "teams_core".to_owned(),
                via: "teams_core".to_owned(),
                to: "sqlx".to_owned(),
                what: ForbiddenKind::Package,
            },
        ]
    );
}

#[test]
fn resolved_features_include_optional_and_build_io_but_exclude_dev_and_stopped_edges() {
    // Cargo generated this graph from local packages, then its absolute root
    // was normalized to /fixture. No registry or live services are needed.
    let graph = PackageGraph::from_json(include_str!("fixtures/core_metadata.json")).unwrap();
    let mut config: LayerConfig = toml::from_str(SPLIT_LAYERS).unwrap();
    config
        .layers
        .iter_mut()
        .find(|layer| layer.name == "core")
        .unwrap()
        .forbid
        .as_mut()
        .unwrap()
        .packages
        .push("reqwest".to_owned());
    let workspace = graph.workspace();
    let crates = workspace
        .iter()
        .map(|package| {
            krate(
                package.name(),
                package
                    .manifest_path()
                    .parent()
                    .unwrap()
                    .strip_prefix(workspace.root())
                    .unwrap()
                    .as_str(),
            )
        })
        .collect::<Vec<_>>();
    // Use the recorded graph's path for the traversal stop.
    config.ignore.push(
        crates
            .iter()
            .find(|krate| krate.name == "workspace-hack")
            .unwrap()
            .path
            .clone(),
    );

    let reaches = resolve_reaches(&graph, &config, &crates).unwrap();
    let forbidden = check_forbidden(&config, &crates, &reaches).unwrap();

    assert_eq!(
        forbidden,
        vec![
            Forbidden {
                krate: "demo_core".to_owned(),
                via: "demo_core".to_owned(),
                to: "aws-sdk-s3".to_owned(),
                what: ForbiddenKind::Package,
            },
            Forbidden {
                krate: "demo_core".to_owned(),
                via: "demo_core".to_owned(),
                to: "sqlx".to_owned(),
                what: ForbiddenKind::Package,
            },
            Forbidden {
                krate: "demo_core".to_owned(),
                via: "demo_core".to_owned(),
                to: "tokio".to_owned(),
                what: ForbiddenKind::Features(vec!["net".to_owned()]),
            },
            Forbidden {
                krate: "demo_core".to_owned(),
                via: "runtime".to_owned(),
                to: "sqlx".to_owned(),
                what: ForbiddenKind::Package,
            },
        ]
    );
}

#[test]
fn platform_family_roles_preserve_unrelated_platform_and_core_boundaries() {
    let config: LayerConfig = toml::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../.config/layers.toml"
    )))
    .unwrap();
    let families = [
        "rate_limit",
        "stream",
        "macro_authorization",
        "macro_event_broker",
    ];
    let mut crates = vec![
        krate("user_events", "crates/platform/user_events"),
        krate("platform_sentinel", "crates/platform/platform_sentinel"),
        krate("type_sentinel", "crates/types/type_sentinel"),
    ];
    let mut edges = vec![
        Edge {
            from: "user_events".into(),
            to: "macro_event_broker_core".into(),
            kind: EdgeKind::Normal,
        },
        Edge {
            from: "platform_sentinel".into(),
            to: "type_sentinel".into(),
            kind: EdgeKind::Normal,
        },
    ];
    for family in families {
        crates.push(krate(family, &format!("crates/platform/{family}")));
        for part in ["core", "inbound", "outbound"] {
            let name = format!("{family}_{part}");
            crates.push(krate(&name, &format!("crates/platform/{family}/{part}")));
            edges.push(Edge {
                from: family.into(),
                to: name,
                kind: EdgeKind::Normal,
            });
        }
    }
    let (layers, _, unassigned) = assign(&config, &crates).unwrap();
    assert!(unassigned.is_empty());
    assert_eq!(layers["user_events"].name, "domain");
    assert_eq!(layers["platform_sentinel"].name, "platform");
    for family in families {
        assert_eq!(layers[family].name, "domain");
        for part in ["core", "inbound", "outbound"] {
            assert_eq!(layers[&format!("{family}_{part}")].name, part);
        }
    }
    assert!(
        check(&config, &crates, &edges)
            .unwrap()
            .violations
            .is_empty()
    );
    let forbidden_edges = vec![
        Edge {
            from: "platform_sentinel".into(),
            to: "macro_event_broker_core".into(),
            kind: EdgeKind::Normal,
        },
        Edge {
            from: "platform_sentinel".into(),
            to: "rate_limit_outbound".into(),
            kind: EdgeKind::Normal,
        },
        Edge {
            from: "rate_limit_core".into(),
            to: "rate_limit_outbound".into(),
            kind: EdgeKind::Normal,
        },
    ];
    let report = check(&config, &crates, &forbidden_edges).unwrap();
    assert_eq!(report.violations.len(), 3);
    assert!(report.allowed.is_empty());
    let reaches = BTreeMap::from([(
        "rate_limit_core".into(),
        Reach {
            links: vec![
                link("rate_limit_core", "reqwest", false),
                link("rate_limit_core", "macro_event_broker", true),
            ],
            ..Reach::default()
        },
    )]);
    let forbidden = check_forbidden(&config, &crates, &reaches).unwrap();
    assert_eq!(forbidden.len(), 2);
    assert!(
        forbidden
            .iter()
            .any(|f| f.to == "reqwest" && matches!(&f.what, ForbiddenKind::Package))
    );
    assert!(forbidden.iter().any(
        |f| matches!(&f.what, ForbiddenKind::Facade { core } if core == "macro_event_broker_core")
    ));
}

#[test]
fn pure_service_schema_role_does_not_admit_service_dependencies_into_core() {
    let config: LayerConfig = toml::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../.config/layers.toml"
    )))
    .unwrap();
    let crates = vec![
        krate(
            "sync_service_bebop_schema",
            "services/sync_service/bebop_schema",
        ),
        krate("sync_service", "services/sync_service"),
        krate("unrelated_service", "services/unrelated_service"),
        krate(
            "document_sync_router",
            "crates/documents/document_sync_router",
        ),
        krate(
            "document_sync_router_core",
            "crates/documents/document_sync_router/core",
        ),
        krate("type_sentinel", "crates/types/type_sentinel"),
        krate("platform_sentinel", "crates/platform/platform_sentinel"),
    ];
    let (layers, _, unassigned) = assign(&config, &crates).unwrap();
    assert!(unassigned.is_empty());
    assert_eq!(layers["sync_service_bebop_schema"].name, "types");
    assert_eq!(layers["sync_service"].name, "services");
    assert_eq!(layers["unrelated_service"].name, "services");
    assert_eq!(layers["document_sync_router_core"].name, "core");
    let schema_edges: Vec<_> = [
        "document_sync_router",
        "document_sync_router_core",
        "sync_service",
    ]
    .into_iter()
    .map(|from| Edge {
        from: from.into(),
        to: "sync_service_bebop_schema".into(),
        kind: EdgeKind::Normal,
    })
    .collect();
    let report = check(&config, &crates, &schema_edges).unwrap();
    assert!(report.violations.is_empty());
    assert!(
        report
            .stale_allows
            .iter()
            .all(|allow| allow.to != "sync_service_bebop_schema")
    );
    let service_edges: Vec<_> = [
        "document_sync_router_core",
        "type_sentinel",
        "platform_sentinel",
        "sync_service",
    ]
    .into_iter()
    .map(|from| Edge {
        from: from.into(),
        to: "unrelated_service".into(),
        kind: EdgeKind::Normal,
    })
    .collect();
    let report = check(&config, &crates, &service_edges).unwrap();
    assert_eq!(report.violations.len(), 4);
    assert!(report.allowed.is_empty());
}

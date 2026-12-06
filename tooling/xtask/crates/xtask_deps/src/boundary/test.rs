use super::violations;

#[test]
fn connect_may_use_connect_and_platform_crates() {
    assert!(
        violations(
            "connect_service",
            ["connect_registry", "macro_tower_layers", "workspace-hack"]
        )
        .is_empty()
    );
}

#[test]
fn connect_may_not_use_macro_product_crates() {
    assert_eq!(
        violations("connect_service", ["macro_db_client"]).len(),
        1,
        "macro_db_client is not a platform crate"
    );
}

#[test]
fn macro_may_use_the_client() {
    assert!(violations("connectors", ["connect_client"]).is_empty());
}

#[test]
fn macro_may_not_use_connect_internals() {
    assert_eq!(
        violations("connectors", ["connect_registry", "connect_client"]),
        [
            "connectors -> connect_registry: a Macro package may use only connect_client from Connect"
        ]
    );
}

#[test]
fn names_like_connect_are_not_connect() {
    assert!(violations("connection_gateway_service", ["connection"]).is_empty());
}

#[test]
fn the_client_uses_no_other_connect_package() {
    assert!(violations("connect_client", ["macro_tower_layers", "workspace-hack"]).is_empty());
    assert_eq!(
        violations("connect_client", ["connect_platform"]),
        [
            "connect_client -> connect_platform: connect_client may use no other Connect package, since Macro packages depend on it"
        ]
    );
}

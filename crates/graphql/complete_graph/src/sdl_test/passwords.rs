//! The Passwords GraphQL surface carries metadata only. Every type reachable
//! from `GraphqlUser.passwordVault`, the vault mutations and
//! `passwordVaultUpdates` is pinned to an
//! exact field list, so a new field fails here until someone reviews it, and
//! no `Password*` type may have a field named like a secret.

use std::collections::{BTreeMap, BTreeSet};

use apollo_compiler::schema::ExtendedType;

/// Types reached from the vault that are not the vault's own: shared markers.
const SHARED: &[&str] = &["GraphqlCacheDeletion"];

fn expected() -> BTreeMap<&'static str, Vec<&'static str>> {
    BTreeMap::from([
        (
            "PasswordVault",
            vec![
                "agentAccess",
                "agentAccess(agentAccountId: ID!)",
                "agentAccess(cursor: String)",
                "agentAccess(limit: Int!)",
                "agentAccessRequests",
                "agentAccessRequests(cursor: String)",
                "agentAccessRequests(limit: Int!)",
                "folders",
                "id",
                "item",
                "item(id: ID!)",
                "itemAgentAccess",
                "itemAgentAccess(cursor: String)",
                "itemAgentAccess(itemId: ID!)",
                "itemAgentAccess(limit: Int!)",
                "items",
                "items(cursor: String)",
                "items(filter: PasswordItemFilter)",
                "items(limit: Int!)",
            ],
        ),
        ("PasswordItemPage", vec!["items", "nextCursor"]),
        (
            "PasswordItem",
            vec![
                "canEdit",
                "canGrantToAgent",
                "canGrantToAgent(agentId: ID!)",
                "canManage",
                "createdAt",
                "creatorId",
                "credentialUse",
                "favorite",
                "folderId",
                "grants",
                "hasTotp",
                "id",
                "kind",
                "lastUsedAt",
                "name",
                "shareCount",
                "shared",
                "sharedWithTeam",
                "updatedAt",
                "url",
                "vaultId",
                "version",
            ],
        ),
        (
            "PasswordItemKind",
            vec![
                "API",
                "CARD",
                "IDENTITY",
                "LOGIN",
                "NOTE",
                "VERIFICATION_CODE",
            ],
        ),
        ("PasswordGrant", vec!["granteeId", "kind", "permission"]),
        ("PasswordGranteeKind", vec!["TEAM", "USER"]),
        ("PasswordPermission", vec!["EDIT", "VIEW"]),
        ("PasswordCredentialUse", vec!["header", "hosts", "scheme"]),
        ("PasswordCredentialScheme", vec!["BEARER", "HEADER"]),
        ("PasswordFolder", vec!["id", "name", "parentId", "vaultId"]),
        (
            "PasswordAgentAccessState",
            vec!["access", "agentAccountId", "itemId", "request"],
        ),
        (
            "PasswordAgentAccessRequest",
            vec![
                "agentAccountId",
                "id",
                "itemId",
                "permission",
                "revision",
                "status",
                "updatedAt",
                "vaultId",
            ],
        ),
        (
            "PasswordAgentAccessRequestPage",
            vec!["nextCursor", "requests"],
        ),
        ("PasswordAgentAccessStatePage", vec!["nextCursor", "states"]),
        (
            "PasswordAgentRequestStatus",
            vec!["APPROVED", "DENIED", "PENDING", "REVOKED"],
        ),
        (
            "PasswordAgentItemAccess",
            vec![
                "grantPermission",
                "permissionRevision",
                "status",
                "useBasis",
            ],
        ),
        (
            "PasswordAgentAccessStatus",
            vec!["PENDING", "REQUEST_ACCESS", "USABLE"],
        ),
        (
            "PasswordAgentUseBasis",
            vec!["APPROVED_GRANT", "CREATOR_GRANT"],
        ),
        ("PasswordFolderDeletion", vec!["folders", "unfiledItemIds"]),
        (
            "PasswordItemChange",
            vec!["GraphqlCacheDeletion", "PasswordItem"],
        ),
        (
            "PasswordItemFilter",
            vec![
                "favoritesOnly",
                "folderId",
                "grantableToAgent",
                "kinds",
                "search",
            ],
        ),
        (
            "PasswordGrantInput",
            vec!["granteeId", "kind", "permission"],
        ),
        ("PasswordAgentRequestDecision", vec!["DENY", "EDIT", "VIEW"]),
        (
            "PasswordAgentRevokeScope",
            vec!["APPROVAL", "GRANT_AND_APPROVAL"],
        ),
        (
            "PasswordVaultUpdate",
            vec![
                "GraphqlCacheDeletion",
                "PasswordAgentAccessRequest",
                "PasswordFolder",
                "PasswordItem",
            ],
        ),
    ])
}

/// Field, argument, input-field and enum-value names one type exposes.
fn members(ty: &ExtendedType) -> (Vec<String>, Vec<String>) {
    let mut names = Vec::new();
    let mut references = Vec::new();
    match ty {
        ExtendedType::Object(object) => {
            for (name, field) in &object.fields {
                names.push(name.to_string());
                references.push(field.ty.inner_named_type().to_string());
                for argument in &field.arguments {
                    names.push(format!("{name}({}: {})", argument.name, argument.ty));
                    references.push(argument.ty.inner_named_type().to_string());
                }
            }
        }
        ExtendedType::InputObject(input) => {
            for (name, field) in &input.fields {
                names.push(name.to_string());
                references.push(field.ty.inner_named_type().to_string());
            }
        }
        ExtendedType::Enum(values) => {
            names.extend(values.values.keys().map(ToString::to_string));
        }
        ExtendedType::Union(union) => {
            names.extend(union.members.iter().map(ToString::to_string));
            references.extend(union.members.iter().map(ToString::to_string));
        }
        _ => {}
    }
    names.sort();
    (names, references)
}

#[test]
fn the_vault_surface_is_exactly_the_reviewed_metadata_fields() {
    let schema =
        apollo_compiler::Schema::parse_and_validate(crate::build_schema().sdl(), "schema.graphql")
            .expect("generated SDL is valid");

    // Roots: the viewer's vault, and every mutation whose name mentions a password.
    let mut pending: Vec<String> = Vec::new();
    let ExtendedType::Object(user) = schema.types.get("GraphqlUser").expect("user type") else {
        panic!("GraphqlUser must be an object");
    };
    let vault = user
        .fields
        .get("passwordVault")
        .expect("passwordVault field");
    pending.push(vault.ty.inner_named_type().to_string());
    let mutation_root = schema
        .schema_definition
        .mutation
        .as_ref()
        .expect("mutation root")
        .to_string();
    let ExtendedType::Object(mutations) =
        schema.types.get(mutation_root.as_str()).expect("mutations")
    else {
        panic!("the mutation root must be an object");
    };
    // Every mutation that takes or returns a Password type, with its
    // arguments: a new argument is reviewed here like a new field.
    let mut mutation_signatures = Vec::new();
    for (name, field) in &mutations.fields {
        let touches_vault = field.ty.inner_named_type().as_str().starts_with("Password")
            || field.arguments.iter().any(|argument| {
                argument
                    .ty
                    .inner_named_type()
                    .as_str()
                    .starts_with("Password")
            });
        if name.as_str().contains("Password") || touches_vault {
            mutation_signatures.push(format!(
                "{name}({}): {}",
                field
                    .arguments
                    .iter()
                    .map(|argument| format!("{}: {}", argument.name, argument.ty))
                    .collect::<Vec<_>>()
                    .join(", "),
                field.ty
            ));
            pending.push(field.ty.inner_named_type().to_string());
            for argument in &field.arguments {
                pending.push(argument.ty.inner_named_type().to_string());
            }
        }
    }
    mutation_signatures.sort();
    let subscription_root = schema
        .schema_definition
        .subscription
        .as_ref()
        .expect("subscription root")
        .to_string();
    let ExtendedType::Object(subscriptions) = schema
        .types
        .get(subscription_root.as_str())
        .expect("subscriptions")
    else {
        panic!("the subscription root must be an object");
    };
    let vault_updates = subscriptions
        .fields
        .get("passwordVaultUpdates")
        .expect("passwordVaultUpdates subscription");
    assert_eq!(
        vault_updates
            .arguments
            .iter()
            .map(|argument| format!("{}: {}", argument.name, argument.ty))
            .collect::<Vec<_>>(),
        ["vaultId: ID!"]
    );
    pending.push(vault_updates.ty.inner_named_type().to_string());
    assert_eq!(
        mutation_signatures,
        [
            "clearPasswordItemCredentialUse(vaultId: ID!, itemId: ID!): PasswordItemChange!",
            "createPasswordFolder(vaultId: ID!, id: ID!, name: String!, parentId: ID): PasswordFolder!",
            "deletePasswordFolder(vaultId: ID!, folderId: ID!): PasswordFolderDeletion!",
            "deletePasswordItem(vaultId: ID!, itemId: ID!): GraphqlCacheDeletion!",
            "movePasswordFolder(vaultId: ID!, folderId: ID!, parentId: ID): PasswordFolder!",
            "movePasswordItem(vaultId: ID!, itemId: ID!, folderId: ID, expectedVersion: Int!): PasswordItemChange!",
            "renamePasswordFolder(vaultId: ID!, folderId: ID!, name: String!): PasswordFolder!",
            "resolvePasswordAgentAccessRequest(vaultId: ID!, itemId: ID!, requestId: ID!, decision: PasswordAgentRequestDecision!, expectedRevision: Int!): PasswordItemChange!",
            "revokePasswordAgentAccess(vaultId: ID!, itemId: ID!, agentAccountId: ID!, scope: PasswordAgentRevokeScope!, expectedPermissionRevision: Int!): PasswordItemChange!",
            "setPasswordItemFavorite(vaultId: ID!, itemId: ID!, favorite: Boolean!): PasswordItemChange!",
            "sharePasswordItem(vaultId: ID!, itemId: ID!, grants: [PasswordGrantInput!]!): PasswordItemChange!",
        ]
    );

    let mut reached: BTreeMap<String, Vec<String>> = BTreeMap::new();
    while let Some(name) = pending.pop() {
        if reached.contains_key(&name) || SHARED.contains(&name.as_str()) {
            continue;
        }
        let ty = schema
            .types
            .get(name.as_str())
            .expect("referenced type exists");
        if ty.is_built_in() || matches!(ty, ExtendedType::Scalar(_)) {
            continue;
        }
        let (names, references) = members(ty);
        reached.insert(name, names);
        pending.extend(references);
    }
    let expected: BTreeMap<String, Vec<String>> = expected()
        .into_iter()
        .map(|(name, fields)| {
            (
                name.to_owned(),
                fields.into_iter().map(String::from).collect(),
            )
        })
        .collect();
    assert_eq!(reached, expected);
}

#[test]
fn no_password_type_has_a_field_named_like_a_secret() {
    let schema =
        apollo_compiler::Schema::parse_and_validate(crate::build_schema().sdl(), "schema.graphql")
            .expect("generated SDL is valid");
    // `hasTotp` says a code is set up; anything else naming one is a value.
    let secret = |name: &str| {
        let lower = name.to_ascii_lowercase();
        [
            "password",
            "username",
            "note",
            "secret",
            "seed",
            "value",
            "code",
            "cvv",
            "cardnumber",
            "totp",
            "otp",
            "pin",
        ]
        .iter()
        .any(|word| lower.contains(word))
            && name != "hasTotp"
            || name == "fields"
    };
    let mut offenders = BTreeSet::new();
    for (type_name, ty) in &schema.types {
        if !type_name.as_str().contains("Password") {
            continue;
        }
        for name in members(ty).0.iter().map(|name| {
            // An argument reads `field(argument: Type)`: check the argument's name.
            name.split_once('(')
                .and_then(|(_, rest)| rest.split_once(':'))
                .map_or(name.as_str(), |(argument, _)| argument)
                .to_owned()
        }) {
            // Enum values name templates and states, and union members name
            // types, not data.
            if matches!(ty, ExtendedType::Enum(_) | ExtendedType::Union(_)) {
                continue;
            }
            if secret(&name) {
                offenders.insert(format!("{type_name}.{name}"));
            }
        }
    }
    // And every argument of a mutation that touches the vault.
    let mutation_root = schema
        .schema_definition
        .mutation
        .as_ref()
        .expect("mutation root")
        .to_string();
    if let Some(ExtendedType::Object(mutations)) = schema.types.get(mutation_root.as_str()) {
        for (name, field) in &mutations.fields {
            let touches_vault = name.as_str().contains("Password")
                || field.ty.inner_named_type().as_str().starts_with("Password")
                || field.arguments.iter().any(|argument| {
                    argument
                        .ty
                        .inner_named_type()
                        .as_str()
                        .starts_with("Password")
                });
            if !touches_vault {
                continue;
            }
            for argument in &field.arguments {
                if secret(argument.name.as_str()) {
                    offenders.insert(format!("{name}({})", argument.name));
                }
            }
        }
    }
    assert!(offenders.is_empty(), "secret-like fields: {offenders:?}");
}

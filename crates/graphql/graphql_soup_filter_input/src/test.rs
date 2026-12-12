use filter_ast::Expr;
use item_filters::ast::{
    channel::ChannelThreadLiteral, chat::ChatLiteral, document::DocumentLiteral,
};
use serde_json::{Value, json};

use super::*;

#[test]
fn open_date_ranges_materialize_without_invented_boundaries() {
    let ast = materialize_graphql_filter(json!({"propertiesFilter": {"literal": {
        "propertyDefinitionId": "00000001-0000-0000-0000-000000000004",
        "value": {"dateRange": {"end": "2026-10-21T00:00:00+05:30"}}
    }}}))
    .unwrap();
    assert!(
        matches!(ast.properties_filter.as_deref(), Some(Expr::Literal(PropertiesLiteral {
        value: PropertyMatchValue::DateRange(range), ..
    })) if range.start.is_none() && range.end.unwrap().to_rfc3339() == "2026-10-20T18:30:00+00:00")
    );
    assert!(
        materialize_graphql_filter(json!({"propertiesFilter": {"literal": {
            "propertyDefinitionId": "00000001-0000-0000-0000-000000000004",
            "value": {"dateRange": {"start": "invalid"}}
        }}}))
        .is_err()
    );
}

#[test]
fn document_missing_dates_preserve_negation() {
    let ast =
        materialize_graphql_filter(json!({"documentFilter": {"not": {"literal": {"property": {
            "propertyDefinitionId": "00000001-0000-0000-0000-000000000004",
            "value": {"dateRange": {}}
        }}}}}))
        .unwrap();
    assert!(matches!(
        ast.document_filter.as_deref(),
        Some(Expr::Not(inner)) if matches!(inner.as_ref(),
            Expr::Literal(DocumentLiteral::Property(PropertiesLiteral {
                value: PropertyMatchValue::DateRange(item_filters::ast::properties::DateRange { start: None, end: None, whole_days_in: None }), ..
            }))
        )
    ));
}

fn generated_filter_fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/generated-soup-filter.json")).unwrap()
}

#[test]
fn favorites_filter_materializes_without_changing_entity_scope() {
    let mut input = generated_filter_fixture();
    input["favoritesOnly"] = json!(true);
    let ast = materialize_graphql_filter(input).unwrap();
    assert_eq!(ast.favorites_only, Some(true));
    assert!(ast.email_filter.tree.is_some());
}

#[test]
fn generated_typescript_variables_materialize_authoritative_ast() {
    let ast = materialize_graphql_filter(generated_filter_fixture()).unwrap();

    assert!(matches!(
        ast.document_filter.as_deref(),
        Some(Expr::And(left, right))
            if matches!(left.as_ref(), Expr::Or(_, _))
                && matches!(right.as_ref(), Expr::Literal(DocumentLiteral::UpdatedAt(_)))
    ));
    assert!(matches!(
        ast.chat_filter.as_deref(),
        Some(Expr::Not(expr))
            if matches!(expr.as_ref(), Expr::Literal(ChatLiteral::Owner(_)))
    ));
    assert!(ast.email_filter.tree.is_some());
}

#[test]
fn serde_and_graphql_entrypoints_materialize_identically() {
    let value = generated_filter_fixture();
    let from_json = materialize_graphql_filter(value.clone()).unwrap();
    let input: GraphqlEntityFilterAst = serde_json::from_value(value).unwrap();
    let from_graphql_type = input.into_ast().unwrap();

    assert_eq!(
        serde_json::to_value(from_json).unwrap(),
        serde_json::to_value(from_graphql_type).unwrap()
    );
}

#[test]
fn rejects_rest_ast_shape() {
    let error = materialize_graphql_filter(json!({
        "df": { "l": { "id": "00000000-0000-0000-0000-000000000001" } }
    }))
    .unwrap_err();

    assert!(matches!(error, MaterializeError::Shape(_)));
}

fn balanced_file_types(leaves: usize) -> Value {
    if leaves == 1 {
        return json!({"literal":{"fileType":"md"}});
    }
    json!({"or":{"left":balanced_file_types(leaves / 2), "right":balanced_file_types(leaves - leaves / 2)}})
}

#[test]
fn finite_file_picker_unions_fit_but_unbounded_json_forests_do_not() {
    // 512 leaves are 1,023 expression nodes, but 2,559 JSON values after wrappers.
    let input = json!({"documentFilter":balanced_file_types(512)});
    assert!(materialize_graphql_filter(input.clone()).is_ok());
    let graphql: GraphqlEntityFilterAst = serde_json::from_value(input).unwrap();
    assert!(graphql.into_ast().is_ok());
    let oversized = json!({"documentFilter":balanced_file_types(1024)});
    assert!(matches!(
        materialize_graphql_filter(oversized),
        Err(MaterializeError::Bounds(_))
    ));
}

#[test]
fn rejects_pathological_depth_before_materialization() {
    let mut expression = json!({
        "literal": { "id": "00000000-0000-0000-0000-000000000001" }
    });
    for _ in 0..MAX_FILTER_DEPTH {
        expression = json!({ "not": expression });
    }

    let error = materialize_graphql_filter(json!({ "documentFilter": expression })).unwrap_err();
    assert!(matches!(error, MaterializeError::Bounds(_)));
}

#[test]
fn rejects_oversized_strings_before_domain_parsing() {
    let error = materialize_graphql_filter(json!({
        "documentFilter": {
            "literal": { "owner": "x".repeat(MAX_FILTER_STRING_BYTES + 1) }
        }
    }))
    .unwrap_err();

    assert!(matches!(error, MaterializeError::Bounds(_)));
}

#[test]
fn property_entity_type_conversion_rejects_unsupported_variants() {
    let property_filter = |entity_type| {
        json!({
            "propertiesFilter": {
                "literal": {
                    "propertyDefinitionId": "00000000-0000-0000-0000-000000000001",
                    "entityType": entity_type,
                    "value": {
                        "entityRef": "00000000-0000-0000-0000-000000000002"
                    }
                }
            }
        })
    };

    let error = materialize_graphql_filter(property_filter(json!("CONTACT"))).unwrap_err();
    assert!(matches!(error, MaterializeError::Conversion(_)));

    let calls = materialize_graphql_filter(property_filter(json!("CALL_RECORD"))).unwrap();
    assert!(matches!(
        calls.properties_filter.as_deref(),
        Some(Expr::Literal(PropertiesLiteral {
            entity_type: Some(PropertyEntityType::CallRecord),
            ..
        }))
    ));
    let ast = materialize_graphql_filter(property_filter(Value::Null)).unwrap();
    let Some(Expr::Literal(literal)) = ast.properties_filter.as_deref() else {
        panic!("expected property literal")
    };
    assert!(literal.entity_type.is_none());
}

#[test]
fn initiative_filters_materialize_for_browser_and_server() {
    let id = Uuid::from_u128(42);
    for literal in [
        json!({"include": true}),
        json!({"id": id.to_string()}),
        json!({"owner": "macro|user@example.com"}),
        json!({"nameContains": "Launch"}),
        json!({"dueBefore": "2026-10-01T00:00:00Z"}),
        json!({"dueAfter": "2026-09-01T00:00:00Z"}),
        json!({"notificationState": "UNSEEN"}),
    ] {
        let value = json!({"initiativeFilter": {"literal": literal}});
        let ast = materialize_graphql_filter(value.clone()).unwrap();
        let input: GraphqlEntityFilterAst = serde_json::from_value(value).unwrap();
        assert!(ast.initiative_filter.is_some());
        assert_eq!(
            serde_json::to_value(ast).unwrap(),
            serde_json::to_value(input.into_ast().unwrap()).unwrap()
        );
    }
    for literal in [
        json!({"include": false}),
        json!({"id": "invalid"}),
        json!({"dueBefore": "invalid"}),
    ] {
        assert!(
            materialize_graphql_filter(json!({"initiativeFilter": {"literal": literal}})).is_err()
        );
    }
    assert!(
        materialize_graphql_filter(json!({}))
            .unwrap()
            .initiative_filter
            .is_none()
    );
}

#[test]
fn initiative_property_filters_preserve_entity_scope() {
    let ast = materialize_graphql_filter(json!({
        "initiativeFilter": {"literal": {"include": true}},
        "propertiesFilter": {"literal": {
            "propertyDefinitionId": "00000001-0000-0000-0000-000000000002",
            "entityType": "INITIATIVE",
            "value": {"selectOption": "00000001-0000-0000-0002-000000000001"}
        }}
    }))
    .unwrap();
    assert!(matches!(
        ast.properties_filter.as_deref(),
        Some(Expr::Literal(PropertiesLiteral {
            entity_type: Some(PropertyEntityType::Initiative),
            ..
        }))
    ));
}

#[test]
fn database_row_include_materializes_and_false_is_rejected() {
    let input = json!({"databaseRowFilter": {"literal": {"include": true}}});
    let ast = materialize_graphql_filter(input.clone()).unwrap();
    assert_eq!(
        ast.database_row_filter.as_deref(),
        Some(&Expr::val(DatabaseRowLiteral::Include))
    );
    let graphql: GraphqlEntityFilterAst = serde_json::from_value(input).unwrap();
    assert_eq!(
        serde_json::to_value(ast).unwrap(),
        serde_json::to_value(graphql.into_ast().unwrap()).unwrap()
    );
    assert!(
        materialize_graphql_filter(json!({
            "databaseRowFilter": {"literal": {"include": false}}
        }))
        .is_err()
    );
    assert!(
        materialize_graphql_filter(json!({}))
            .unwrap()
            .database_row_filter
            .is_none()
    );
}

#[test]
fn a_database_row_filter_names_a_table_or_a_row() {
    use item_filters::ast::database_row::DatabaseRowLiteral;

    let ast = materialize_graphql_filter(json!({
        "databaseRowFilter": { "or": {
            "left": { "literal": { "tableId": "7ab00000-0000-0000-0000-000000000001" } },
            "right": { "literal": { "id": "70000000-0000-0000-0000-000000000001" } }
        } }
    }))
    .unwrap();

    assert_eq!(
        ast.database_row_filter.as_deref(),
        Some(&Expr::or(
            Expr::val(DatabaseRowLiteral::TableId(Uuid::from_u128(
                0x7ab00000_0000_0000_0000_000000000001
            ))),
            Expr::val(DatabaseRowLiteral::Id(Uuid::from_u128(
                0x70000000_0000_0000_0000_000000000001
            ))),
        ))
    );
    assert!(
        materialize_graphql_filter(json!({
            "databaseRowFilter": { "literal": { "tableId": "not-a-uuid" } }
        }))
        .is_err()
    );
    assert!(
        materialize_graphql_filter(json!({}))
            .unwrap()
            .database_row_filter
            .is_none()
    );
}

#[test]
fn channel_thread_has_replies_materializes_for_browser_and_server() {
    for has_replies in [true, false] {
        let value = json!({
            "channelThreadFilter": {"literal": {"hasReplies": has_replies}}
        });
        let ast = materialize_graphql_filter(value.clone()).unwrap();
        assert!(matches!(
            ast.channel_thread_filter.as_deref(),
            Some(Expr::Literal(ChannelThreadLiteral::HasReplies(v))) if *v == has_replies
        ));
        let input: GraphqlEntityFilterAst = serde_json::from_value(value).unwrap();
        assert_eq!(
            serde_json::to_value(ast).unwrap(),
            serde_json::to_value(input.into_ast().unwrap()).unwrap()
        );
    }
}

#[test]
fn crm_document_literals_materialize_for_browser_and_server() {
    let company_id = "0198a1b2-c3d4-7e5f-8061-728394a5b700";
    let value = json!({
        "documentFilter": {"or": {
            "left": {"literal": {"property": {
                "propertyDefinitionId": "00000001-0000-0000-0000-00000000000c",
                "value": {"entityRef": company_id}
            }}},
            "right": {"literal": {"emailAttachmentParticipant": {"domain": "acme.com"}}}
        }}
    });
    let ast = materialize_graphql_filter(value.clone()).unwrap();
    let input: GraphqlEntityFilterAst = serde_json::from_value(value).unwrap();
    assert_eq!(
        serde_json::to_value(&ast).unwrap(),
        serde_json::to_value(input.into_ast().unwrap()).unwrap()
    );

    let Some(Expr::Or(left, right)) = ast.document_filter.as_deref() else {
        panic!("expected an OR of the two CRM literals")
    };
    assert!(matches!(
        left.as_ref(),
        Expr::Literal(DocumentLiteral::Property(PropertiesLiteral {
            entity_type: None,
            value: PropertyMatchValue::EntityRef(id),
            ..
        })) if id.to_string() == company_id
    ));
    assert!(matches!(
        right.as_ref(),
        Expr::Literal(DocumentLiteral::EmailAttachmentParticipant(
            item_filters::ast::email::Email::Domain(domain)
        )) if domain == "acme.com"
    ));
}

#[test]
fn crm_association_materializes_for_browser_and_server() {
    let company_id = "0198a1b2-c3d4-7e5f-8061-728394a5b700";
    let contact_id = "0198a1b2-c3d4-7e5f-8061-728394a5b701";
    let value = json!({
        "crmAssociation": {"company": company_id},
        "documentFilter": {"or": {
            "left": {"literal": {"crmAssociated": {"contact": contact_id}}},
            "right": {"literal": {"nameContains": "Renewal"}}
        }}
    });
    let ast = materialize_graphql_filter(value.clone()).unwrap();
    let input: GraphqlEntityFilterAst = serde_json::from_value(value).unwrap();
    assert_eq!(
        serde_json::to_value(&ast).unwrap(),
        serde_json::to_value(input.into_ast().unwrap()).unwrap()
    );

    assert_eq!(
        ast.crm_association,
        Some(CrmAssociation::Company(
            Uuid::parse_str(company_id).unwrap()
        ))
    );
    let Some(Expr::Or(left, right)) = ast.document_filter.as_deref() else {
        panic!("expected an OR of the association and the name literal")
    };
    assert!(matches!(
        left.as_ref(),
        Expr::Literal(DocumentLiteral::CrmAssociated(CrmAssociation::Contact(id)))
            if id.to_string() == contact_id
    ));
    assert!(matches!(
        right.as_ref(),
        Expr::Literal(DocumentLiteral::NameContains(name)) if name == "Renewal"
    ));
    assert!(
        materialize_graphql_filter(json!({"crmAssociation": {"company": "not-a-uuid"}})).is_err()
    );
}

#[test]
fn contacts_are_opt_in_and_normalize_full_email_filters() {
    assert!(
        materialize_graphql_filter(json!({}))
            .unwrap()
            .crm_contact_filter
            .is_none()
    );
    let ast = materialize_graphql_filter(json!({
        "crmContactFilter": { "and": {
            "left": { "literal": { "teamId": "00000000-0000-0000-0000-000000000011" } },
            "right": { "literal": { "email": "  Pat+Alias@Example.com " } }
        } }
    }))
    .unwrap();
    let tree = serde_json::to_value(ast.crm_contact_filter).unwrap();
    assert_eq!(tree["&"][1]["l"]["email"], "pat+alias@example.com");
    assert!(
        materialize_graphql_filter(
            json!({ "crmContactFilter": { "literal": { "include": false } } })
        )
        .is_err()
    );
}

#[test]
fn activity_association_accepts_only_true() {
    let ast = materialize_graphql_filter(json!({"crmAssociation": {"activity": true}})).unwrap();
    assert_eq!(ast.crm_association, Some(CrmAssociation::Activity));
    assert_eq!(
        serde_json::to_value(CrmAssociation::Activity).unwrap(),
        json!("activity")
    );
    assert!(materialize_graphql_filter(json!({"crmAssociation": {"activity": false}})).is_err());
}

#[test]
fn email_subject_is_trimmed_and_blank_subjects_are_rejected() {
    let ast = materialize_graphql_filter(
        json!({"emailFilter": {"tree": {"literal": {"subject": " FYI "}}}}),
    )
    .unwrap();
    assert!(matches!(
        ast.email_filter.tree.as_deref(),
        Some(Expr::Literal(EmailLiteral::Subject(query))) if query.as_str() == "FYI"
    ));

    assert!(
        materialize_graphql_filter(
            json!({"emailFilter": {"tree": {"literal": {"subject": "  "}}}})
        )
        .is_err()
    );
}

#[test]
fn email_attachment_kinds_materialize() {
    use item_filters::ast::email::AttachmentKind;

    let ast = materialize_graphql_filter(
        json!({"emailFilter": {"tree": {"literal": {"attachment": "PDF"}}}}),
    )
    .unwrap();
    assert!(matches!(
        ast.email_filter.tree.as_deref(),
        Some(Expr::Literal(EmailLiteral::Attachment(AttachmentKind::Pdf)))
    ));
}

#[test]
fn email_labels_materialize_and_reject_malformed_ids() {
    let id = Uuid::from_u128(7);
    let ast = materialize_graphql_filter(
        json!({"emailFilter": {"tree": {"literal": {"label": id.to_string()}}}}),
    )
    .unwrap();
    assert!(matches!(
        ast.email_filter.tree.as_deref(),
        Some(Expr::Literal(EmailLiteral::Label(label))) if *label == id
    ));
    assert!(
        materialize_graphql_filter(
            json!({"emailFilter": {"tree": {"literal": {"label": "not-a-uuid"}}}})
        )
        .is_err()
    );
}

#[test]
fn crm_scope_input_is_validated_and_lowercased_like_the_typed_filters() {
    let ast =
        materialize_graphql_filter(json!({"emailFilter": {"crmScope": {"domains": ["Acme.COM"]}}}))
            .unwrap();
    assert_eq!(
        ast.email_filter.crm_scope,
        Some(item_filters::ast::CrmScope::Domains(vec![
            "acme.com".to_string()
        ]))
    );
    for scope in [
        json!({"domains": ["not a domain"]}),
        json!({"addresses": ["not-an-address"]}),
        json!({"domains": []}),
    ] {
        assert!(
            materialize_graphql_filter(json!({"emailFilter": {"crmScope": scope}})).is_err(),
            "{scope} is rejected"
        );
    }
}

/// The CRM email filters the web app sends over GraphQL (written by its
/// translator tests) must read exactly what REST reads for the same lists:
/// the same scope tag, and the scope's tree ANDed after the caller's tree.
#[test]
fn web_crm_scoped_email_filters_match_the_rest_expansion() {
    use item_filters::ast::{CrmScope, email::EmailLiteral, email::expand_crm_scope};

    let cases = [
        (
            include_str!("../fixtures/web-crm-domains-email-filter.json"),
            expand_crm_scope(
                vec!["Acme.example.com".into(), "acme.example.org".into()],
                vec![],
            ),
            Some(Expr::Literal(EmailLiteral::Importance(true))),
            CrmScope::Domains(vec!["acme.example.com".into(), "acme.example.org".into()]),
        ),
        (
            include_str!("../fixtures/web-crm-addresses-email-filter.json"),
            expand_crm_scope(vec![], vec!["Person@Example.com".into()]),
            None,
            CrmScope::Addresses(vec!["person@example.com".into()]),
        ),
    ];
    for (fixture, expanded, caller_tree, scope) in cases {
        let ast = materialize_graphql_filter(serde_json::from_str(fixture).unwrap()).unwrap();
        let (scope_tree, rest_scope) = expanded.unwrap().unwrap();
        let rest_tree = match caller_tree {
            Some(tree) => Expr::and(tree, scope_tree),
            None => scope_tree,
        };
        assert_eq!(rest_scope, scope);
        assert_eq!(ast.email_filter.crm_scope, Some(scope));
        assert_eq!(
            serde_json::to_value(ast.email_filter.tree.as_deref()).unwrap(),
            serde_json::to_value(Some(&rest_tree)).unwrap()
        );
    }
}

#[test]
fn materializes_share_source_for_every_drive_kind() {
    use item_filters::ast::{
        database::DatabaseLiteral, form::FormLiteral, share_source::ShareSource,
    };

    let input: GraphqlEntityFilterAst = serde_json::from_value(serde_json::json!({
        "documentFilter": { "literal": { "shareSource": "DIRECT" } },
        "projectFilter": { "literal": { "shareSource": "TEAM_OR_CHANNEL" } },
        "databaseFilter": { "literal": { "shareSource": "DIRECT" } },
        "formFilter": { "literal": { "shareSource": "TEAM_OR_CHANNEL" } }
    }))
    .expect("deserialize GraphqlEntityFilterAst");

    let ast = input.into_ast().expect("materialize EntityFilterAst");
    assert!(matches!(
        ast.document_filter.as_deref(),
        Some(Expr::Literal(DocumentLiteral::ShareSource(
            ShareSource::Direct
        )))
    ));
    assert!(matches!(
        ast.project_filter.as_deref(),
        Some(Expr::Literal(ProjectLiteral::ShareSource(
            ShareSource::TeamOrChannel
        )))
    ));
    assert!(matches!(
        ast.database_filter.as_deref(),
        Some(Expr::Literal(DatabaseLiteral::ShareSource(
            ShareSource::Direct
        )))
    ));
    assert!(matches!(
        ast.form_filter.as_deref(),
        Some(Expr::Literal(FormLiteral::ShareSource(
            ShareSource::TeamOrChannel
        )))
    ));
}

#[test]
fn option_groups_materialize_and_reject_non_group_names() {
    let ast = materialize_graphql_filter(json!({"propertiesFilter": {"literal": {
        "propertyDefinitionId": "00000001-0000-0000-0000-000000000002",
        "value": {"optionGroup": "completed"}
    }}}))
    .unwrap();
    assert!(matches!(
        ast.properties_filter.as_deref(),
        Some(Expr::Literal(PropertiesLiteral {
            value: PropertyMatchValue::OptionGroup(group),
            ..
        })) if group.as_str() == "completed"
    ));
    assert!(
        materialize_graphql_filter(json!({"propertiesFilter": {"literal": {
            "propertyDefinitionId": "00000001-0000-0000-0000-000000000002",
            "value": {"optionGroup": "Completed'; --"}
        }}}))
        .is_err()
    );
}

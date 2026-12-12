use std::str::FromStr;

use super::*;
use crate::{CallFilters, CallStatus, ForeignEntityFilters, PropertyFilter};
use cool_asserts::assert_matches;
use model_file_type::FileType;
use serde_json::json;
use uuid::Uuid;

use super::properties;

#[test]
fn it_works_with_file_type() {
    let res: Result<Vec<_>, _> = ["pdf", "md", "txt", "html"]
        .into_iter()
        .map(FileType::from_str)
        .collect();

    assert_matches!(
        res.unwrap(),
        [FileType::Pdf, FileType::Md, FileType::Txt, FileType::Html]
    );
}

#[test]
fn it_expands_filters() {
    let document_id = Uuid::new_v4();
    let project_id = Uuid::new_v4();
    let f = EntityFilters {
        document_filters: DocumentFilters {
            file_types: vec!["pdf".to_string(), "txt".to_string()],
            document_ids: vec![document_id.to_string()],
            project_ids: vec![project_id.to_string()],
            owners: vec!["macro|hello@test.com".to_string()],
            importance: Some(true),
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .document_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "&": [
            {
                "&": [
                    {
                        "&": [
                            {
                                "&": [
                                    {
                                        "|": [
                                            {
                                                "l": {
                                                    "ft": "pdf",
                                                }
                                            },
                                            {
                                                "l": {
                                                    "ft": "txt"
                                                }
                                            }
                                        ]
                                    },
                                    {
                                        "l": {
                                            "id": document_id
                                        }
                                    }
                                ]
                            },
                            {
                                "l": {
                                    "pid": project_id
                                }
                            }
                        ]
                    },
                    {
                        "l": {
                            "o": "macro|hello@test.com"
                        }
                    }
                ]
            },
            {
                "l": {
                    "imp": true
                }
            }
        ]
    });

    assert_eq!(json, exp);
}

#[test]
fn it_expands_file_associations() {
    let f = EntityFilters {
        document_filters: DocumentFilters {
            file_types: vec!["assoc:vector".to_string()],
            document_ids: vec![],
            project_ids: vec![],
            owners: vec![],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .document_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    println!("{}", serde_json::to_string_pretty(&json).unwrap());

    let exp = serde_json::json!({
      "|": [
        {
          "|": [
            {
              "|": [
                {
                  "|": [
                    {
                      "|": [
                        {
                          "|": [
                            {
                              "|": [
                                {
                                  "l": {
                                    "ft": "ai"
                                  }
                                },
                                {
                                  "l": {
                                    "ft": "eps"
                                  }
                                }
                              ]
                            },
                            {
                              "l": {
                                "ft": "ps"
                              }
                            }
                          ]
                        },
                        {
                          "l": {
                            "ft": "dxf"
                          }
                        }
                      ]
                    },
                    {
                      "l": {
                        "ft": "dwg"
                      }
                    }
                  ]
                },
                {
                  "l": {
                    "ft": "fig"
                  }
                }
              ]
            },
            {
              "l": {
                "ft": "psd"
              }
            }
          ]
        },
        {
          "l": {
            "ft": "psb"
          }
        }
      ]
    });
    assert_eq!(json, exp);
}

#[test]
fn it_expands_other_association() {
    let f = EntityFilters {
        document_filters: DocumentFilters {
            file_types: vec!["assoc:other".to_string()],
            document_ids: vec![],
            project_ids: vec![],
            owners: vec![],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .document_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_string(&ast).unwrap();

    assert_eq!(json.trim(), include_str!("tests/other.json").trim());
}

#[test]
fn native_spreadsheets_have_an_explicit_filter_and_are_not_other_files() {
    assert_eq!(
        document::resolve_file_types("spreadsheet"),
        vec![FileType::Spreadsheet]
    );
    assert!(!document::resolve_file_types("assoc:other").contains(&FileType::Spreadsheet));
}

#[test]
fn it_expands_email_thread_ids() {
    let thread_id = Uuid::new_v4();
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            email_thread_ids: vec![thread_id.to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .email_filter
            .tree
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "l": {
            "ThreadId": thread_id
        }
    });

    assert_eq!(json, exp);
}

#[test]
fn it_expands_email_done_to_inbox_visibility() {
    for (done, inbox_visible) in [(true, false), (false, true)] {
        let f = EntityFilters {
            email_filters: crate::EmailFilters {
                done: Some(done),
                ..Default::default()
            },
            ..Default::default()
        };

        let ast = Arc::into_inner(
            EntityFilterAst::new_from_filters(f)
                .unwrap()
                .unwrap()
                .email_filter
                .tree
                .unwrap(),
        )
        .unwrap();

        assert_eq!(
            serde_json::to_value(ast).unwrap(),
            json!({ "l": { "InboxVisible": inbox_visible } })
        );
    }
}

#[test]
fn email_filters_without_done_are_empty() {
    assert!(crate::EmailFilters::default().is_empty());
    assert!(
        !crate::EmailFilters {
            done: Some(false),
            ..Default::default()
        }
        .is_empty()
    );
}

#[test]
fn it_expands_email_attachments_to_any_of_the_kinds() {
    use crate::ast::email::AttachmentKind;
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            attachments: vec![
                AttachmentKind::Pdf,
                AttachmentKind::Image,
                AttachmentKind::Pdf,
            ],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .email_filter
            .tree
            .unwrap(),
    )
    .unwrap();

    assert_eq!(
        serde_json::to_value(ast).unwrap(),
        serde_json::to_value(Expr::or(
            Expr::Literal(email::EmailLiteral::Attachment(AttachmentKind::Pdf)),
            Expr::Literal(email::EmailLiteral::Attachment(AttachmentKind::Image)),
        ))
        .unwrap()
    );
}

#[test]
fn expanding_an_email_view_into_a_list_filter_is_an_error() {
    for view in [crate::EmailSearchView::Sent, crate::EmailSearchView::Drafts] {
        let f = EntityFilters {
            email_filters: crate::EmailFilters {
                view: Some(view),
                ..Default::default()
            },
            ..Default::default()
        };

        assert!(matches!(
            EntityFilterAst::new_from_filters(f),
            Err(ExpandErr::SearchOnlyEmailFilter("view"))
        ));
    }
}

#[test]
fn expanding_a_typed_search_condition_into_a_list_filter_is_an_error() {
    let conditions = [
        (
            "text_matches",
            crate::EmailFilters {
                text_matches: vec![crate::EmailTextMatch {
                    part: crate::EmailTextPart::Subject,
                    text: "lunch".to_string(),
                    exclude: false,
                }],
                ..Default::default()
            },
        ),
        (
            "exclude_views",
            crate::EmailFilters {
                exclude_views: vec![crate::EmailSearchView::Sent],
                ..Default::default()
            },
        ),
        (
            "favorite",
            crate::EmailFilters {
                favorite: Some(false),
                ..Default::default()
            },
        ),
        (
            "sent_before",
            crate::EmailFilters {
                sent_before: Some(chrono::DateTime::UNIX_EPOCH),
                ..Default::default()
            },
        ),
    ];

    for (name, email_filters) in conditions {
        assert!(!email_filters.is_empty());
        let f = EntityFilters {
            email_filters,
            ..Default::default()
        };

        assert!(matches!(
            EntityFilterAst::new_from_filters(f),
            Err(ExpandErr::SearchOnlyEmailFilter(filter)) if filter == name
        ));
    }
}

#[test]
fn email_filters_with_a_view_or_attachments_are_not_empty() {
    assert!(
        !crate::EmailFilters {
            view: Some(crate::EmailSearchView::Drafts),
            ..Default::default()
        }
        .is_empty()
    );
    assert!(
        !crate::EmailFilters {
            attachments: vec![crate::ast::email::AttachmentKind::Document],
            ..Default::default()
        }
        .is_empty()
    );
}

#[test]
fn it_expands_email_thread_ids_with_sender() {
    let thread_id = Uuid::new_v4();
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            senders: vec!["test@example.com".to_string()],
            email_thread_ids: vec![thread_id.to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .email_filter
            .tree
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    // Should be AND of sender and thread_id
    assert!(json.get("&").is_some());
}

#[test]
fn it_expands_channel_types() {
    let f = EntityFilters {
        channel_filters: crate::ChannelFilters {
            channel_types: vec!["public".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .channel_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "l": {
            "ChannelType": "public"
        }
    });

    assert_eq!(json, exp);
}

#[test]
fn it_expands_is_participant() {
    let f = EntityFilters {
        channel_filters: crate::ChannelFilters {
            is_participant: Some(false),
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .channel_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "l": {
            "IsParticipant": false
        }
    });

    assert_eq!(json, exp);
}

#[test]
fn it_expands_multiple_channel_types() {
    let f = EntityFilters {
        channel_filters: crate::ChannelFilters {
            channel_types: vec!["public".to_string(), "direct_message".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .channel_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    // Should be OR of two channel types
    assert!(json.get("|").is_some());
}

#[test]
fn it_expands_channel_type_with_channel_id() {
    let channel_id = Uuid::new_v4();
    let f = EntityFilters {
        channel_filters: crate::ChannelFilters {
            channel_ids: vec![channel_id.to_string()],
            channel_types: vec!["private".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .channel_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    // Should be AND of channel_id and channel_type
    assert!(json.get("&").is_some());
}

#[test]
fn it_expands_channel_thread_filters() {
    let thread_id = Uuid::new_v4();
    let channel_id = Uuid::new_v4();
    let f = EntityFilters {
        channel_thread_filters: crate::ChannelThreadFilters {
            thread_ids: vec![thread_id.to_string()],
            channel_ids: vec![channel_id.to_string()],
            root_sender_ids: vec!["macro|hello@test.com".to_string()],
            participant_ids: vec!["macro|participant@test.com".to_string()],
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .channel_thread_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    assert!(json.get("&").is_some());
}

#[test]
fn it_expands_single_channel_thread_id() {
    let thread_id = Uuid::new_v4();
    let f = EntityFilters {
        channel_thread_filters: crate::ChannelThreadFilters {
            thread_ids: vec![thread_id.to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .channel_thread_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "l": {
            "ThreadId": thread_id
        }
    });

    assert_eq!(json, exp);
}

#[test]
fn it_expands_single_channel_thread_participant() {
    let f = EntityFilters {
        channel_thread_filters: crate::ChannelThreadFilters {
            participant_ids: vec!["macro|participant@test.com".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .channel_thread_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "l": {
            "Participant": "macro|participant@test.com"
        }
    });

    assert_eq!(json, exp);
}

#[test]
fn notification_filter_dto_rejects_legacy_booleans_and_invalid_states() {
    for value in [
        json!({"done": true, "seen": false}),
        json!({"states": ["active"]}),
        json!({"states": [true]}),
    ] {
        assert!(serde_json::from_value::<crate::NotificationFilters>(value).is_err());
    }
}

#[test]
fn repeated_notification_states_do_not_build_an_unbounded_ast() {
    let filter = EntityFilters {
        document_filters: DocumentFilters {
            notification_filters: crate::NotificationFilters {
                states: vec![crate::NotificationState::Unseen; 10_000],
            },
            ..Default::default()
        },
        ..Default::default()
    };
    let ast = EntityFilterAst::new_from_filters(filter).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(ast.document_filter.unwrap()).unwrap(),
        json!({"l": {"ns": "unseen"}})
    );
}

#[test]
fn it_expands_document_notification_filters() {
    let f = EntityFilters {
        document_filters: DocumentFilters {
            notification_filters: crate::NotificationFilters {
                states: vec![crate::NotificationState::Unseen],
            },
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .document_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_string(&ast).unwrap();
    assert_eq!(json, r#"{"l":{"ns":"unseen"}}"#);
}

#[test]
fn it_expands_document_task_include_cbm_atm_nc_as_or() {
    let f = EntityFilters {
        document_filters: DocumentFilters {
            file_types: vec!["pdf".to_string()],
            task_filters: crate::TaskFilters {
                include_cbm_atm_nc: Some(true),
            },
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .document_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    assert!(
        json.get("|").is_some(),
        "include flag should OR with base filters"
    );
    let as_text = serde_json::to_string(&json).unwrap();
    assert!(as_text.contains(r#""cbm":true"#));
}

#[test]
fn task_include_cbm_atm_nc_false_is_noop() {
    let f = EntityFilters {
        document_filters: DocumentFilters {
            task_filters: crate::TaskFilters {
                include_cbm_atm_nc: Some(false),
            },
            ..Default::default()
        },
        ..Default::default()
    };

    assert!(
        EntityFilterAst::new_from_filters(f).unwrap().is_none(),
        "false should be equivalent to not setting the include flag"
    );
}

#[test]
fn it_expands_single_property_select_option() {
    let prop_def_id = Uuid::new_v4();
    let option_id = Uuid::new_v4();
    let f = EntityFilters {
        property_filters: vec![PropertyFilter {
            property_definition_id: prop_def_id.to_string(),
            entity_type: Some("TASK".to_string()),
            option_ids: vec![option_id.to_string()],
            entity_ids: vec![],
            ..Default::default()
        }],
        ..Default::default()
    };

    let ast_result = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    assert!(ast_result.properties_filter.is_some());
}

#[test]
fn it_expands_multiple_option_ids_as_or() {
    let prop_def_id = Uuid::new_v4();
    let option_a = Uuid::new_v4();
    let option_b = Uuid::new_v4();
    let f = EntityFilters {
        property_filters: vec![PropertyFilter {
            property_definition_id: prop_def_id.to_string(),
            entity_type: Some("TASK".to_string()),
            option_ids: vec![option_a.to_string(), option_b.to_string()],
            entity_ids: vec![],
            ..Default::default()
        }],
        ..Default::default()
    };

    let ast_result = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let ast = Arc::into_inner(ast_result.properties_filter.unwrap()).unwrap();

    let json = serde_json::to_value(ast).unwrap();
    // Two options should be OR'd together
    assert!(
        json.get("|").is_some(),
        "multiple option_ids should OR together"
    );
}

#[test]
fn it_expands_entity_ref_filter() {
    let prop_def_id = Uuid::new_v4();
    let entity_id = "macro|user@test.com".to_string();
    let f = EntityFilters {
        property_filters: vec![PropertyFilter {
            property_definition_id: prop_def_id.to_string(),
            entity_type: Some("TASK".to_string()),
            option_ids: vec![],
            entity_ids: vec![entity_id.clone()],
            ..Default::default()
        }],
        ..Default::default()
    };

    let ast_result = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let ast = Arc::into_inner(ast_result.properties_filter.unwrap()).unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "l": {
            "pd": prop_def_id,
            "et": "TASK",
            "v": { "er": entity_id }
        }
    });

    assert_eq!(json, exp);
}

#[test]
fn it_ands_multiple_property_filters() {
    let status_id = Uuid::new_v4();
    let priority_id = Uuid::new_v4();
    let option_a = Uuid::new_v4();
    let option_b = Uuid::new_v4();
    let f = EntityFilters {
        property_filters: vec![
            PropertyFilter {
                property_definition_id: status_id.to_string(),
                entity_type: Some("TASK".to_string()),
                option_ids: vec![option_a.to_string()],
                entity_ids: vec![],
                ..Default::default()
            },
            PropertyFilter {
                property_definition_id: priority_id.to_string(),
                entity_type: Some("TASK".to_string()),
                option_ids: vec![option_b.to_string()],
                entity_ids: vec![],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let ast_result = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let ast = Arc::into_inner(ast_result.properties_filter.unwrap()).unwrap();

    let json = serde_json::to_value(ast).unwrap();
    // Two property filters should be AND'd together
    assert!(
        json.get("&").is_some(),
        "multiple property filters should AND together"
    );
}

#[test]
fn it_ors_mixed_option_and_entity_ref_within_single_filter() {
    let prop_def_id = Uuid::new_v4();
    let option_id = Uuid::new_v4();
    let entity_id = "some-entity-id".to_string();
    let f = EntityFilters {
        property_filters: vec![PropertyFilter {
            property_definition_id: prop_def_id.to_string(),
            entity_type: Some("TASK".to_string()),
            option_ids: vec![option_id.to_string()],
            entity_ids: vec![entity_id],
            ..Default::default()
        }],
        ..Default::default()
    };

    let ast_result = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let ast = Arc::into_inner(ast_result.properties_filter.unwrap()).unwrap();

    let json = serde_json::to_value(ast).unwrap();
    // option_id and entity_id should be OR'd within the same filter
    assert!(
        json.get("|").is_some(),
        "option_ids and entity_ids within one filter should OR together"
    );
}

#[test]
fn empty_property_filters_produce_no_ast() {
    let f = EntityFilters {
        property_filters: vec![],
        ..Default::default()
    };

    assert!(
        EntityFilterAst::new_from_filters(f).unwrap().is_none(),
        "empty property_filters should produce no AST"
    );
}

#[test]
fn property_filter_with_empty_values_produce_no_ast() {
    let prop_def_id = Uuid::new_v4();
    let f = EntityFilters {
        property_filters: vec![PropertyFilter {
            property_definition_id: prop_def_id.to_string(),
            entity_type: Some("TASK".to_string()),
            option_ids: vec![],
            entity_ids: vec![],
            ..Default::default()
        }],
        ..Default::default()
    };

    assert!(
        EntityFilterAst::new_from_filters(f).unwrap().is_none(),
        "property filter with no values should produce no AST"
    );
}

#[test]
fn it_expands_property_filter_without_entity_type() {
    let prop_def_id = Uuid::new_v4();
    let option_id = Uuid::new_v4();
    let f = EntityFilters {
        property_filters: vec![PropertyFilter {
            property_definition_id: prop_def_id.to_string(),
            entity_type: None,
            option_ids: vec![option_id.to_string()],
            entity_ids: vec![],
            ..Default::default()
        }],
        ..Default::default()
    };

    let ast_result = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let ast = Arc::into_inner(ast_result.properties_filter.unwrap()).unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "l": {
            "pd": prop_def_id,
            "v": { "so": option_id }
        }
    });

    // entity_type should be absent in serialization when None
    assert_eq!(json, exp);
}

#[test]
fn it_expands_property_filter_with_entity_type() {
    let prop_def_id = Uuid::new_v4();
    let option_id = Uuid::new_v4();
    let f = EntityFilters {
        property_filters: vec![PropertyFilter {
            property_definition_id: prop_def_id.to_string(),
            entity_type: Some("TASK".to_string()),
            option_ids: vec![option_id.to_string()],
            entity_ids: vec![],
            ..Default::default()
        }],
        ..Default::default()
    };

    let ast_result = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let ast = Arc::into_inner(ast_result.properties_filter.unwrap()).unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "l": {
            "pd": prop_def_id,
            "et": "TASK",
            "v": { "so": option_id }
        }
    });

    // entity_type should be present when Some
    assert_eq!(json, exp);
}

#[test]
fn it_expands_single_document_sub_type() {
    let f = EntityFilters {
        document_filters: DocumentFilters {
            sub_types: vec!["task".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .document_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "l": {
            "dst": "task"
        }
    });

    assert_eq!(json, exp);
}

#[test]
fn it_expands_sub_type_with_file_type() {
    let f = EntityFilters {
        document_filters: DocumentFilters {
            file_types: vec!["pdf".to_string()],
            sub_types: vec!["task".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .document_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    // Should be AND of file_type and sub_type
    assert!(
        json.get("&").is_some(),
        "file_type and sub_type should AND together"
    );
    let as_text = serde_json::to_string(&json).unwrap();
    assert!(as_text.contains(r#""dst":"task""#));
    assert!(as_text.contains(r#""ft":"pdf""#));
}

#[test]
fn invalid_sub_type_returns_error() {
    let f = EntityFilters {
        document_filters: DocumentFilters {
            sub_types: vec!["nonexistent".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    assert!(
        EntityFilterAst::new_from_filters(f).is_err(),
        "invalid sub type should return an error"
    );
}

#[test]
fn empty_sub_types_produce_no_ast() {
    let f = EntityFilters {
        document_filters: DocumentFilters {
            sub_types: vec![],
            ..Default::default()
        },
        ..Default::default()
    };

    assert!(
        EntityFilterAst::new_from_filters(f).unwrap().is_none(),
        "empty sub_types should produce no AST"
    );
}

#[test]
fn invalid_entity_type_returns_error() {
    let prop_def_id = Uuid::new_v4();
    let option_id = Uuid::new_v4();
    let f = EntityFilters {
        property_filters: vec![PropertyFilter {
            property_definition_id: prop_def_id.to_string(),
            entity_type: Some("TASK'; DROP TABLE documents; --".to_string()),
            option_ids: vec![option_id.to_string()],
            entity_ids: vec![],
            ..Default::default()
        }],
        ..Default::default()
    };

    assert!(
        EntityFilterAst::new_from_filters(f).is_err(),
        "SQL injection in entity_type should be rejected"
    );
}

#[test]
fn entity_ref_with_single_quote_returns_error() {
    let prop_def_id = Uuid::new_v4();
    let f = EntityFilters {
        property_filters: vec![PropertyFilter {
            property_definition_id: prop_def_id.to_string(),
            entity_type: Some("TASK".to_string()),
            option_ids: vec![],
            entity_ids: vec!["x'); DROP TABLE documents; --".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };

    assert!(
        EntityFilterAst::new_from_filters(f).is_err(),
        "SQL injection in entity_ids should be rejected"
    );
}

#[test]
fn entity_ref_ast_deserialization_rejects_injection() {
    let json = serde_json::json!({
        "l": {
            "pd": Uuid::new_v4(),
            "et": "TASK",
            "v": { "er": "x'); DROP TABLE documents; --" }
        }
    });

    let result = serde_json::from_value::<filter_ast::Expr<properties::PropertiesLiteral>>(json);
    assert!(
        result.is_err(),
        "direct AST deserialization should reject SQL injection in EntityRef"
    );
}

#[test]
fn entity_type_ast_deserialization_rejects_invalid() {
    let json = serde_json::json!({
        "l": {
            "pd": Uuid::new_v4(),
            "et": "INVALID_TYPE",
            "v": { "so": Uuid::new_v4() }
        }
    });

    let result = serde_json::from_value::<filter_ast::Expr<properties::PropertiesLiteral>>(json);
    assert!(
        result.is_err(),
        "direct AST deserialization should reject invalid entity type"
    );
}

#[test]
fn call_filter_status_expands_status_only() {
    let f = CallFilters {
        status: Some(CallStatus::Missed),
        ..Default::default()
    };
    let ast = CallFilters::expand_ast(f)
        .unwrap()
        .expect("status filter should expand to a literal");
    let json = serde_json::to_value(&ast).unwrap();
    let exp = json!({ "l": { "Status": "MISSED" } });
    assert_eq!(json, exp);
}

#[test]
fn call_filter_status_expands_channel_and_status_as_and() {
    let channel_id = Uuid::new_v4();
    let f = CallFilters {
        channel_ids: vec![channel_id.to_string()],
        status: Some(CallStatus::Unattended),
        ..Default::default()
    };
    let ast = CallFilters::expand_ast(f).unwrap().unwrap();
    let json = serde_json::to_value(&ast).unwrap();
    let exp = json!({
        "&": [
            { "l": { "ChannelId": channel_id } },
            { "l": { "Status": "UNATTENDED" } }
        ]
    });
    assert_eq!(json, exp);
}

#[test]
fn it_expands_call_filter_with_attended_only() {
    let f = CallFilters {
        attended: Some(true),
        ..Default::default()
    };
    let ast = CallFilters::expand_ast(f)
        .unwrap()
        .expect("attended filter should expand to a literal");
    let json = serde_json::to_value(&ast).unwrap();
    let exp = json!({ "l": { "Attended": true } });
    assert_eq!(json, exp);
}

#[test]
fn it_expands_call_filter_with_attended_false() {
    let f = CallFilters {
        attended: Some(false),
        ..Default::default()
    };
    let ast = CallFilters::expand_ast(f).unwrap().unwrap();
    let json = serde_json::to_value(&ast).unwrap();
    let exp = json!({ "l": { "Attended": false } });
    assert_eq!(json, exp);
}

#[test]
fn it_expands_call_filter_with_channel_and_attended_as_and() {
    let channel_id = Uuid::new_v4();
    let f = CallFilters {
        channel_ids: vec![channel_id.to_string()],
        attended: Some(true),
        ..Default::default()
    };
    let ast = CallFilters::expand_ast(f).unwrap().unwrap();
    let json = serde_json::to_value(&ast).unwrap();
    let exp = json!({
        "&": [
            { "l": { "ChannelId": channel_id } },
            { "l": { "Attended": true } }
        ]
    });
    assert_eq!(json, exp);
}

#[test]
fn it_expands_call_filter_with_call_ids() {
    let call_id = Uuid::new_v4();
    let f = CallFilters {
        call_ids: vec![call_id.to_string()],
        ..Default::default()
    };
    let ast = CallFilters::expand_ast(f).unwrap().unwrap();
    let json = serde_json::to_value(&ast).unwrap();
    let exp = json!({ "l": { "CallId": call_id } });
    assert_eq!(json, exp);
}

#[test]
fn it_expands_call_filter_without_attended_is_none_when_empty() {
    let f = CallFilters::default();
    let ast = CallFilters::expand_ast(f).unwrap();
    assert!(ast.is_none(), "empty filter should expand to None");
}

#[test]
fn foreign_entity_empty_filters_produce_no_ast() {
    let ast = ForeignEntityFilters::expand_ast(ForeignEntityFilters::default()).unwrap();
    assert!(ast.is_none(), "empty filter should expand to None");
}

#[test]
fn foreign_entity_ids_parse_as_uuid_literals() {
    let id = Uuid::new_v4();
    let f = EntityFilters {
        foreign_entity_filters: ForeignEntityFilters {
            ids: vec![id.to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .foreign_entity_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "l": {
            "id": id
        }
    });

    assert_eq!(json, exp);
}

#[test]
fn foreign_entity_external_ids_expand_as_or_tree() {
    let f = EntityFilters {
        foreign_entity_filters: ForeignEntityFilters {
            foreign_entity_ids: vec!["external-a".to_string(), "external-b".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .foreign_entity_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "|": [
            { "l": { "feid": "external-a" } },
            { "l": { "feid": "external-b" } }
        ]
    });

    assert_eq!(json, exp);
}

#[test]
fn foreign_entity_sources_expand_as_or_tree() {
    let f = EntityFilters {
        foreign_entity_filters: ForeignEntityFilters {
            foreign_entity_sources: vec!["github".to_string(), "linear".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .foreign_entity_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "|": [
            { "l": { "fes": "github" } },
            { "l": { "fes": "linear" } }
        ]
    });

    assert_eq!(json, exp);
}

#[test]
fn foreign_entity_includes_me_expands_as_me_literal() {
    let f = EntityFilters {
        foreign_entity_filters: ForeignEntityFilters {
            includes_me: true,
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .foreign_entity_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({ "l": "me" });

    assert_eq!(json, exp);
}

#[test]
fn foreign_entity_includes_me_ands_with_sources() {
    let f = EntityFilters {
        foreign_entity_filters: ForeignEntityFilters {
            foreign_entity_sources: vec!["github_pull_request".to_string()],
            includes_me: true,
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .foreign_entity_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "&": [
            { "l": { "fes": "github_pull_request" } },
            { "l": "me" }
        ]
    });

    assert_eq!(json, exp);
}

#[test]
fn foreign_entity_notification_filters_expand_as_literals() {
    let f = EntityFilters {
        foreign_entity_filters: ForeignEntityFilters {
            notification_filters: crate::NotificationFilters {
                states: vec![
                    crate::NotificationState::Done,
                    crate::NotificationState::Unseen,
                ],
            },
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .foreign_entity_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_string(&ast).unwrap();
    assert!(
        json.contains(r#""ns":"done""#),
        "expected done state literal: {json}"
    );
    assert!(
        json.contains(r#""ns":"unseen""#),
        "expected unseen state literal: {json}"
    );
}

#[test]
fn foreign_entity_notification_done_ands_with_source() {
    let f = EntityFilters {
        foreign_entity_filters: ForeignEntityFilters {
            foreign_entity_sources: vec!["github_pull_request".to_string()],
            notification_filters: crate::NotificationFilters {
                states: vec![crate::NotificationState::Done],
            },
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = Arc::into_inner(
        EntityFilterAst::new_from_filters(f)
            .unwrap()
            .unwrap()
            .foreign_entity_filter
            .unwrap(),
    )
    .unwrap();

    let json = serde_json::to_value(ast).unwrap();
    let exp = json!({
        "&": [
            { "l": { "fes": "github_pull_request" } },
            { "l": { "ns": "done" } }
        ]
    });

    assert_eq!(json, exp);
}

#[test]
fn foreign_entity_invalid_id_returns_uuid_error() {
    let f = EntityFilters {
        foreign_entity_filters: ForeignEntityFilters {
            ids: vec!["not-a-uuid".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let err = EntityFilterAst::new_from_filters(f).unwrap_err();
    assert_matches!(err, ExpandErr::Uuid(_));
}

#[test]
fn crm_domains_expand_to_any_direction_or() {
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            crm_domains: vec!["acme.com".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let scope = ast.email_filter.crm_scope.expect("crm scope should be set");
    assert_matches!(scope, CrmScope::Domains(ref ds) if ds == &vec!["acme.com".to_string()]);

    let tree = Arc::into_inner(ast.email_filter.tree.expect("email filter tree set")).unwrap();
    let json = serde_json::to_value(tree).unwrap();
    // OR of Sender/Cc/Bcc/Recipient Domain literals — exact tree shape isn't
    // load-bearing; we just want to confirm any-direction expansion happened.
    let s = json.to_string();
    assert!(s.contains("Sender"));
    assert!(s.contains("Cc"));
    assert!(s.contains("Bcc"));
    assert!(s.contains("Recipient"));
    assert!(s.contains("acme.com"));
}

#[test]
fn crm_addresses_expand_to_any_direction_or() {
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            crm_addresses: vec!["alice@acme.com".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let ast = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let scope = ast.email_filter.crm_scope.expect("crm scope should be set");
    assert_matches!(scope, CrmScope::Addresses(ref a) if a == &vec!["alice@acme.com".to_string()]);

    let tree = Arc::into_inner(ast.email_filter.tree.expect("email filter tree set")).unwrap();
    let json = serde_json::to_value(tree).unwrap();
    let s = json.to_string();
    assert!(s.contains("Sender"));
    assert!(s.contains("Recipient"));
    assert!(s.contains("alice@acme.com"));
}

fn crm_ast(email_filters: crate::EmailFilters) -> EntityFilterAst {
    EntityFilterAst::new_from_filters(EntityFilters {
        email_filters,
        ..Default::default()
    })
    .unwrap()
    .unwrap()
}

#[test]
fn a_scope_requires_its_tree_once() {
    let typed = crm_ast(crate::EmailFilters {
        crm_domains: vec!["Acme.com".to_string()],
        senders: vec!["sender@example.com".to_string()],
        ..Default::default()
    });
    let scope = typed.email_filter.crm_scope.clone().unwrap();
    let tree = typed.email_filter.tree.clone();
    let json = |tree: &LiteralTree<EmailLiteral>| serde_json::to_value(tree).unwrap();

    // The typed filters' tree already has the scope: it is left as it is.
    let kept = email::require_crm_scope(tree.clone(), &scope).unwrap();
    assert!(Arc::ptr_eq(kept.as_ref().unwrap(), tree.as_ref().unwrap()));

    // The tag alone reads the scope's records.
    let scope_only = crm_ast(crate::EmailFilters {
        crm_domains: vec!["acme.com".to_string()],
        ..Default::default()
    })
    .email_filter
    .tree;
    assert_eq!(
        json(&email::require_crm_scope(None, &scope).unwrap()),
        json(&scope_only)
    );

    // Another tree beside the tag gets the scope ANDed in, and only once.
    let other = crm_ast(crate::EmailFilters {
        senders: vec!["sender@example.com".to_string()],
        ..Default::default()
    })
    .email_filter
    .tree;
    let required = email::require_crm_scope(other.clone(), &scope).unwrap();
    assert_eq!(json(&required), json(&tree));
    let again = email::require_crm_scope(required.clone(), &scope).unwrap();
    assert!(Arc::ptr_eq(
        again.as_ref().unwrap(),
        required.as_ref().unwrap()
    ));

    // A scope for other records is not taken for this one.
    let other_scope = CrmScope::Domains(vec!["other.com".to_string()]);
    assert_ne!(
        json(&email::require_crm_scope(tree.clone(), &other_scope).unwrap()),
        json(&tree)
    );
}

#[test]
fn a_scope_that_names_no_valid_record_is_rejected() {
    let domain = CrmScope::Domains(vec!["not a domain".to_string()]);
    assert_matches!(
        email::require_crm_scope(None, &domain),
        Err(ExpandErr::InvalidCrmDomain(_))
    );
    let address = CrmScope::Addresses(vec!["not-an-address".to_string()]);
    assert_matches!(
        email::require_crm_scope(None, &address),
        Err(ExpandErr::InvalidCrmAddress(_))
    );
}

#[test]
fn crm_domains_and_addresses_together_is_rejected() {
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            crm_domains: vec!["acme.com".to_string()],
            crm_addresses: vec!["alice@acme.com".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };
    let err = EntityFilterAst::new_from_filters(f).unwrap_err();
    assert_matches!(err, ExpandErr::CrmDomainsAndAddressesMutuallyExclusive);
}

#[test]
fn crm_domains_rejects_non_domain_string() {
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            crm_domains: vec!["not a domain".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };
    let err = EntityFilterAst::new_from_filters(f).unwrap_err();
    assert_matches!(err, ExpandErr::InvalidCrmDomain(_));
}

#[test]
fn crm_addresses_rejects_unparseable_email() {
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            crm_addresses: vec!["not an email".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };
    let err = EntityFilterAst::new_from_filters(f).unwrap_err();
    assert_matches!(err, ExpandErr::InvalidCrmAddress(_));
}

#[test]
fn empty_crm_lists_produce_no_scope_tag() {
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            senders: vec!["bob@example.com".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };
    let ast = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    assert!(ast.email_filter.crm_scope.is_none());
}

#[test]
fn crm_domains_are_lowercased_in_scope_tag() {
    // Mixed-case input must land in the scope as lowercase, otherwise the
    // CRM pre-check (which uses LOWER(domain) on the SQL side) could miss
    // matches and reject valid requests.
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            crm_domains: vec!["ACME.com".to_string(), "Widgets.IO".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };
    let ast = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let scope = ast.email_filter.crm_scope.expect("scope");
    match scope {
        CrmScope::Domains(d) => {
            assert_eq!(d, vec!["acme.com".to_string(), "widgets.io".to_string()])
        }
        CrmScope::Addresses(_) => panic!("expected Domains variant"),
    }
}

#[test]
fn crm_addresses_are_lowercased_in_scope_tag() {
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            crm_addresses: vec!["Alice@ACME.com".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };
    let ast = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let scope = ast.email_filter.crm_scope.expect("scope");
    match scope {
        CrmScope::Addresses(a) => assert_eq!(a, vec!["alice@acme.com".to_string()]),
        CrmScope::Domains(_) => panic!("expected Addresses variant"),
    }
}

#[test]
fn multiple_crm_domains_or_together_in_tree() {
    // Each domain expands to an any-direction OR of 4 literals. Multiple
    // domains OR with each other at the top of the CRM sub-tree, so the
    // final shape is OR-of-(OR-of-4) for each domain. We don't pin the
    // exact tree shape — just confirm both domains appear in all 4
    // direction literals.
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            crm_domains: vec!["acme.com".to_string(), "widgets.io".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };
    let ast = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let tree = ast.email_filter.tree.as_ref().expect("tree set").as_ref();
    let mut literals: Vec<String> = Vec::new();
    collect_literals(tree, &mut literals);
    // We expect 4 directions × 2 domains = 8 literal occurrences.
    let acme_count = literals.iter().filter(|s| s.contains("acme.com")).count();
    let widgets_count = literals.iter().filter(|s| s.contains("widgets.io")).count();
    assert_eq!(
        acme_count, 4,
        "acme.com should appear in all 4 direction literals"
    );
    assert_eq!(
        widgets_count, 4,
        "widgets.io should appear in all 4 direction literals"
    );
    // And each direction must appear for both:
    for direction in ["Sender", "Cc", "Bcc", "Recipient"] {
        let count = literals.iter().filter(|s| s.contains(direction)).count();
        assert_eq!(
            count, 2,
            "{} should appear once per domain (acme + widgets) = 2",
            direction
        );
    }
}

#[test]
fn crm_scope_ands_with_per_direction_senders() {
    // When a request carries BOTH crm_domains (CRM scope) AND a regular
    // per-direction sender filter, both must appear in the final AST
    // ANDed together. The CRM scope widens visibility; the per-direction
    // filter narrows within that widened scope.
    let f = EntityFilters {
        email_filters: crate::EmailFilters {
            crm_domains: vec!["acme.com".to_string()],
            senders: vec!["bob@elsewhere.com".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };
    let ast = EntityFilterAst::new_from_filters(f).unwrap().unwrap();
    let tree = ast.email_filter.tree.as_ref().expect("tree set").as_ref();
    let mut literals: Vec<String> = Vec::new();
    collect_literals(tree, &mut literals);
    // The per-direction sender must be in the tree.
    assert!(
        literals.iter().any(|s| s.contains("bob@elsewhere.com")),
        "explicit sender filter must survive into the tree"
    );
    // The CRM domain must also be in the tree, on all four directions.
    let acme_count = literals.iter().filter(|s| s.contains("acme.com")).count();
    assert_eq!(acme_count, 4, "CRM domain expanded in all 4 directions");
}

/// Walks the Expr tree and pushes each Literal's JSON string into `out`.
fn collect_literals(expr: &filter_ast::Expr<EmailLiteral>, out: &mut Vec<String>) {
    match expr {
        filter_ast::Expr::And(a, b) | filter_ast::Expr::Or(a, b) => {
            collect_literals(a, out);
            collect_literals(b, out);
        }
        filter_ast::Expr::Not(a) => collect_literals(a, out),
        filter_ast::Expr::Literal(lit) => {
            out.push(serde_json::to_string(lit).unwrap());
        }
    }
}

#[test]
fn crm_scope_rejects_empty_domains_on_deserialize() {
    // Forged payload — an "empty CRM scope" would bypass downstream auth /
    // widening intent. CrmScope's custom Deserialize impl must reject it.
    let err = serde_json::from_str::<CrmScope>(r#"{"Domains":[]}"#).unwrap_err();
    assert!(
        err.to_string().contains("at least one domain"),
        "unexpected error: {err}"
    );
}

#[test]
fn crm_scope_rejects_empty_addresses_on_deserialize() {
    let err = serde_json::from_str::<CrmScope>(r#"{"Addresses":[]}"#).unwrap_err();
    assert!(
        err.to_string().contains("at least one address"),
        "unexpected error: {err}"
    );
}

#[test]
fn crm_scope_accepts_non_empty_variants_on_deserialize() {
    let domains: CrmScope = serde_json::from_str(r#"{"Domains":["acme.com"]}"#).unwrap();
    assert!(matches!(domains, CrmScope::Domains(d) if d == vec!["acme.com".to_string()]));
    let addresses: CrmScope = serde_json::from_str(r#"{"Addresses":["a@acme.com"]}"#).unwrap();
    assert!(matches!(addresses, CrmScope::Addresses(a) if a == vec!["a@acme.com".to_string()]));
}

#[test]
fn properties_filter_can_apply_to_respects_literal_entity_types() {
    use properties::{
        PropertiesLiteral, PropertyEntityType, PropertyMatchValue, properties_filter_can_apply_to,
    };
    let lit = |entity_type| {
        Expr::Literal(PropertiesLiteral {
            property_definition_id: Uuid::new_v4(),
            entity_type,
            value: PropertyMatchValue::SelectOption(Uuid::new_v4()),
        })
    };

    let untyped = lit(None);
    assert!(properties_filter_can_apply_to(
        &untyped,
        &[PropertyEntityType::Thread]
    ));

    let task_only = lit(Some(PropertyEntityType::Task));
    assert!(!properties_filter_can_apply_to(
        &task_only,
        &[PropertyEntityType::Thread]
    ));

    let either = Expr::or(lit(Some(PropertyEntityType::Task)), lit(None));
    assert!(properties_filter_can_apply_to(
        &either,
        &[PropertyEntityType::Thread]
    ));

    let negated = Expr::is_not(lit(Some(PropertyEntityType::Task)));
    assert!(properties_filter_can_apply_to(
        &negated,
        &[PropertyEntityType::Thread]
    ));
}

#[test]
fn properties_filter_matches_propertyless_evaluates_literals_as_false() {
    use properties::{
        PropertiesLiteral, PropertyMatchValue, properties_filter_matches_propertyless,
    };
    let lit = || {
        Expr::Literal(PropertiesLiteral {
            property_definition_id: Uuid::new_v4(),
            entity_type: None,
            value: PropertyMatchValue::SelectOption(Uuid::new_v4()),
        })
    };

    assert!(!properties_filter_matches_propertyless(&lit()));
    assert!(!properties_filter_matches_propertyless(&Expr::or(
        lit(),
        lit()
    )));
    assert!(properties_filter_matches_propertyless(&Expr::is_not(lit())));
    assert!(!properties_filter_matches_propertyless(&Expr::and(
        lit(),
        Expr::is_not(lit())
    )));
}

#[test]
fn requests_crm_admin_finds_hidden_true_anywhere_in_tree() {
    let ast_with = |tree: Expr<CrmCompanyLiteral>| EntityFilterAst {
        crm_company_filter: Some(Arc::new(tree)),
        ..EntityFilterAst::default()
    };

    // Bare literal.
    assert!(ast_with(Expr::val(CrmCompanyLiteral::Hidden(true))).requests_crm_admin());
    // Hidden(false) is visible-only — no admin needed.
    assert!(!ast_with(Expr::val(CrmCompanyLiteral::Hidden(false))).requests_crm_admin());
    // Nested under And with an id filter.
    assert!(
        ast_with(Expr::and(
            Expr::val(CrmCompanyLiteral::Id(Uuid::from_u128(1))),
            Expr::val(CrmCompanyLiteral::Hidden(true)),
        ))
        .requests_crm_admin()
    );
    // Conservative under Not.
    assert!(
        ast_with(Expr::is_not(Expr::val(CrmCompanyLiteral::Hidden(true)))).requests_crm_admin()
    );
    // No crm_company_filter at all.
    assert!(!EntityFilterAst::default().requests_crm_admin());
}

#[test]
fn requests_crm_scope_reflects_email_crm_scope_tag() {
    let mut ast = EntityFilterAst::default();
    assert!(!ast.requests_crm_scope());
    ast.email_filter.crm_scope = Some(CrmScope::Domains(vec!["example.com".into()]));
    assert!(ast.requests_crm_scope());
}

#[test]
fn initiatives_expand_with_properties_without_enabling_legacy_queries() {
    let empty = EntityFilterAst::new_from_filters(EntityFilters::default()).unwrap();
    assert!(empty.is_none());
    let filter = EntityFilters {
        initiative_filters: crate::InitiativeFilters {
            include: true,
            name: Some("Launch".into()),
            ..Default::default()
        },
        property_filters: vec![crate::PropertyFilter {
            property_definition_id: "00000001-0000-0000-0000-000000000002".into(),
            entity_type: Some("INITIATIVE".into()),
            option_ids: vec!["00000000-0000-0000-0000-000000000001".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let ast = EntityFilterAst::new_from_filters(filter).unwrap().unwrap();
    assert!(ast.initiative_filter.is_some());
    assert!(ast.properties_filter.is_some());
}

#[test]
fn initiative_notification_states_opt_in() {
    use initiative::{InitiativeLiteral, initiatives_requested};
    let filter = EntityFilters {
        initiative_filters: crate::InitiativeFilters {
            notification_filters: crate::NotificationFilters {
                states: vec![
                    crate::NotificationState::Unseen,
                    crate::NotificationState::Seen,
                    crate::NotificationState::Unseen,
                ],
            },
            ..Default::default()
        },
        ..Default::default()
    };
    let ast = EntityFilterAst::new_from_filters(filter).unwrap().unwrap();
    let tree = ast.initiative_filter.as_deref().unwrap();
    assert!(initiatives_requested(Some(tree)));
    assert!(matches!(
        tree,
        Expr::Or(a, b)
            if matches!(**a, Expr::Literal(InitiativeLiteral::NotificationState(crate::NotificationState::Unseen)))
                && matches!(**b, Expr::Literal(InitiativeLiteral::NotificationState(crate::NotificationState::Seen)))
    ));
}

#[test]
fn database_rows_are_requested_by_include_or_id_outside_a_not() {
    use database_row::{DatabaseRowLiteral, database_rows_requested};
    let table = Uuid::from_u128(0x7ab1e);
    let row = Uuid::from_u128(0x0001);

    assert!(!database_rows_requested(None));
    assert!(database_rows_requested(Some(&Expr::val(
        DatabaseRowLiteral::Include
    ))));
    assert!(!database_rows_requested(Some(&Expr::is_not(Expr::val(
        DatabaseRowLiteral::Include
    )))));
    assert_eq!(
        serde_json::to_value(DatabaseRowLiteral::Include).unwrap(),
        json!("inc")
    );
    assert!(database_rows_requested(Some(&Expr::val(
        DatabaseRowLiteral::TableId(table)
    ))));
    assert!(database_rows_requested(Some(&Expr::or(
        Expr::val(DatabaseRowLiteral::TableId(table)),
        Expr::val(DatabaseRowLiteral::Id(row)),
    ))));
    assert!(!database_rows_requested(Some(&Expr::is_not(Expr::val(
        DatabaseRowLiteral::TableId(table)
    )))));
    assert!(database_rows_requested(Some(&Expr::and(
        Expr::val(DatabaseRowLiteral::TableId(table)),
        Expr::is_not(Expr::val(DatabaseRowLiteral::Id(row))),
    ))));

    assert_eq!(
        serde_json::to_value(EntityFilterAst {
            database_row_filter: Some(Arc::new(Expr::val(DatabaseRowLiteral::TableId(table)))),
            ..EntityFilterAst::default()
        })
        .unwrap()["drf"],
        json!({ "l": { "t": "00000000-0000-0000-0000-00000007ab1e" } })
    );
}

#[test]
fn crm_document_literals_round_trip_through_the_rest_ast() {
    let company_id = "0198a1b2-c3d4-7e5f-8061-728394a5b700";
    let tree = json!({
        "|": [
            { "l": { "prop": {
                "pd": "00000001-0000-0000-0000-00000000000c",
                "v": { "er": company_id }
            } } },
            { "l": { "eap": { "Domain": "acme.com" } } }
        ]
    });
    let expr: Expr<document::DocumentLiteral> = serde_json::from_value(tree.clone()).unwrap();

    let Expr::Or(left, right) = &expr else {
        panic!("expected an OR, got {expr:?}")
    };
    assert_matches!(
        left.as_ref(),
        Expr::Literal(document::DocumentLiteral::Property(
            properties::PropertiesLiteral {
                entity_type: None,
                value: properties::PropertyMatchValue::EntityRef(_),
                ..
            }
        ))
    );
    assert_matches!(
        right.as_ref(),
        Expr::Literal(document::DocumentLiteral::EmailAttachmentParticipant(
            email::Email::Domain(domain)
        )) if domain == "acme.com"
    );
    assert_eq!(serde_json::to_value(&expr).unwrap(), tree);
}

#[test]
fn crm_association_round_trips_through_the_rest_ast() {
    let company = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b700);
    let contact = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b701);
    let body = json!({
        "crma": { "company": company },
        "df": {
            "&": [
                { "!": { "l": { "dst": "task" } } },
                { "|": [
                    { "l": { "crm": { "contact": contact } } },
                    { "l": { "nc": "Renewal" } }
                ] }
            ]
        }
    });
    let ast: EntityFilterAst = serde_json::from_value(body.clone()).unwrap();

    assert_eq!(ast.crm_association, Some(CrmAssociation::Company(company)));
    assert_eq!(
        ast.crm_associations(),
        vec![
            CrmAssociation::Company(company),
            CrmAssociation::Contact(contact)
        ]
    );
    assert!(!ast.is_empty());
    let value = serde_json::to_value(&ast).unwrap();
    assert_eq!(value["crma"], body["crma"]);
    assert_eq!(value["df"], body["df"]);
}

#[test]
fn crm_associations_deduplicate_repeated_records() {
    let company = CrmAssociation::Company(Uuid::from_u128(1));
    let ast = EntityFilterAst {
        crm_association: Some(company),
        document_filter: Some(Arc::new(Expr::or(
            Expr::val(document::DocumentLiteral::CrmAssociated(company)),
            Expr::is_not(Expr::val(document::DocumentLiteral::CrmAssociated(company))),
        ))),
        ..EntityFilterAst::default()
    };

    assert_eq!(ast.crm_associations(), vec![company]);
    assert!(EntityFilterAst::default().crm_associations().is_empty());
}

#[test]
fn date_property_expansion_preserves_utc_boundaries_and_negates_missing() {
    use properties::{DateRange, PropertyMatchValue};
    let definition = Uuid::from_u128(0x00000001_0000_0000_0000_000000000004);
    let start = chrono::DateTime::parse_from_rfc3339("2025-12-31T23:59:59Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let end = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let make = |range, has_date| {
        EntityFilterAst::new_from_filters(EntityFilters {
            property_filters: vec![PropertyFilter {
                property_definition_id: definition.to_string(),
                entity_type: Some("TASK".into()),
                date_range: range,
                has_date,
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap()
        .unwrap()
    };
    let range = make(
        Some(DateRange {
            start: Some(start),
            end: Some(end),
            whole_days_in: None,
        }),
        None,
    );
    assert_matches!(range.properties_filter.as_deref().unwrap(), Expr::Literal(properties::PropertiesLiteral {
        value: PropertyMatchValue::DateRange(DateRange { start: lower, end: upper, whole_days_in: None }), ..
    }) if *lower == Some(start) && *upper == Some(end));
    let missing = make(None, Some(false));
    assert_matches!(missing.properties_filter.as_deref().unwrap(), Expr::Not(inner)
        if matches!(inner.as_ref(), Expr::Literal(properties::PropertiesLiteral { value: PropertyMatchValue::DateRange(DateRange { start: None, end: None, whole_days_in: None }), .. })));
    let present = make(None, Some(true));
    assert_matches!(
        present.properties_filter.as_deref().unwrap(),
        Expr::Literal(properties::PropertiesLiteral {
            value: PropertyMatchValue::DateRange(DateRange {
                start: None,
                end: None,
                whole_days_in: None,
            }),
            ..
        })
    );
    assert!(make(None, Some(false)).properties_filter.is_some());
    let open_end = make(
        Some(DateRange {
            start: Some(start),
            end: None,
            whole_days_in: None,
        }),
        None,
    );
    assert_matches!(open_end.properties_filter.as_deref().unwrap(), Expr::Literal(properties::PropertiesLiteral { value: PropertyMatchValue::DateRange(DateRange { start: lower, end: None, whole_days_in: None }), .. }) if *lower == Some(start));
    let open_start = make(
        Some(DateRange {
            start: None,
            end: Some(end),
            whole_days_in: None,
        }),
        None,
    );
    assert_matches!(open_start.properties_filter.as_deref().unwrap(), Expr::Literal(properties::PropertiesLiteral { value: PropertyMatchValue::DateRange(DateRange { start: None, end: upper, whole_days_in: None }), .. }) if *upper == Some(end));
}

#[test]
fn agent_session_source_literals_use_the_column_values() {
    use crate::ast::agent_session::{AgentSessionLiteral, AgentSessionSource};

    let tree: Expr<AgentSessionLiteral> =
        serde_json::from_value(json!({ "!": { "l": { "src": "routine" } } })).unwrap();
    assert_matches!(&tree, Expr::Not(inner) => {
        assert_matches!(
            **inner,
            Expr::Literal(AgentSessionLiteral::Source(AgentSessionSource::Routine))
        );
    });
    assert_eq!(
        serde_json::to_value(&tree).unwrap(),
        json!({ "!": { "l": { "src": "routine" } } })
    );
    assert_eq!(<&str>::from(AgentSessionSource::User), "user");
    assert_eq!("routine".parse(), Ok(AgentSessionSource::Routine));
}

#[test]
fn agent_session_visibility_literals_use_the_column_values() {
    use crate::ast::agent_session::{AgentSessionLiteral, AgentSessionVisibility};

    let tree: Expr<AgentSessionLiteral> =
        serde_json::from_value(json!({ "!": { "l": { "vis": "unlisted" } } })).unwrap();
    assert_matches!(&tree, Expr::Not(inner) => {
        assert_matches!(
            **inner,
            Expr::Literal(AgentSessionLiteral::Visibility(AgentSessionVisibility::Unlisted))
        );
    });
    assert_eq!(
        serde_json::to_value(&tree).unwrap(),
        json!({ "!": { "l": { "vis": "unlisted" } } })
    );
    assert_eq!(<&str>::from(AgentSessionVisibility::Listed), "listed");
    assert_eq!("unlisted".parse(), Ok(AgentSessionVisibility::Unlisted));
}

#[test]
fn email_subject_literal_trims_and_bounds_its_text() {
    use crate::ast::email::EmailLiteral;

    let tree: Expr<EmailLiteral> =
        serde_json::from_value(json!({ "l": { "Subject": "  FYI  " } })).unwrap();
    assert_matches!(&tree, Expr::Literal(EmailLiteral::Subject(query)) => {
        assert_eq!(query.as_str(), "FYI");
    });
    assert_eq!(
        serde_json::to_value(&tree).unwrap(),
        json!({ "l": { "Subject": "FYI" } })
    );

    for rejected in [json!("   "), json!("x".repeat(201))] {
        let result: Result<Expr<EmailLiteral>, _> =
            serde_json::from_value(json!({ "l": { "Subject": rejected } }));
        assert!(result.is_err());
    }
    let longest: Expr<EmailLiteral> =
        serde_json::from_value(json!({ "l": { "Subject": "é".repeat(200) } })).unwrap();
    assert_matches!(longest, Expr::Literal(EmailLiteral::Subject(_)));
}

#[test]
fn email_attachment_literal_names_kinds_in_snake_case() {
    use crate::ast::email::{AttachmentKind, EmailLiteral};

    let tree: Expr<EmailLiteral> =
        serde_json::from_value(json!({ "l": { "Attachment": "document" } })).unwrap();
    assert_matches!(
        tree,
        Expr::Literal(EmailLiteral::Attachment(AttachmentKind::Document))
    );
    assert!(
        serde_json::from_value::<Expr<EmailLiteral>>(json!({ "l": { "Attachment": "zip" } }))
            .is_err()
    );
}

#[test]
fn whole_day_zones_take_only_zone_shaped_names() {
    use properties::WholeDayZone;
    for name in [
        "UTC",
        "America/Los_Angeles",
        "America/Argentina/ComodRivadavia",
        "America/Port-au-Prince",
        "Etc/GMT+5",
        "Etc/GMT-14",
    ] {
        assert_eq!(WholeDayZone::new(name).unwrap().as_str(), name);
    }
    for name in ["", "UTC'; --", "Europe/Berlin ", "A".repeat(65).as_str()] {
        assert!(WholeDayZone::new(name).is_err(), "{name:?}");
    }
    let literal =
        json!({"pd": Uuid::nil(), "et": null, "v": {"dr": {"whole_days_in": "UTC' OR TRUE"}}});
    assert!(serde_json::from_value::<properties::PropertiesLiteral>(literal).is_err());
}

#[test]
fn whole_day_zones_reach_every_date_literal_soup_reads_and_replace_old_ones() {
    use properties::{DateRange, PropertiesLiteral, PropertyMatchValue, WholeDayZone};
    let date = |zone: Option<&str>| PropertiesLiteral {
        property_definition_id: Uuid::nil(),
        entity_type: None,
        value: PropertyMatchValue::DateRange(DateRange {
            start: None,
            end: None,
            whole_days_in: zone.map(|zone| WholeDayZone::new(zone).unwrap()),
        }),
    };
    let option = PropertiesLiteral {
        property_definition_id: Uuid::nil(),
        entity_type: None,
        value: PropertyMatchValue::SelectOption(Uuid::nil()),
    };
    let filter = EntityFilterAst {
        properties_filter: Some(Arc::new(Expr::and(
            Expr::val(date(Some("Europe/Berlin"))),
            Expr::is_not(Expr::or(Expr::val(date(None)), Expr::val(option.clone()))),
        ))),
        document_filter: Some(Arc::new(Expr::val(DocumentLiteral::Property(date(None))))),
        ..EntityFilterAst::default()
    };
    let zones = |filter: &EntityFilterAst| {
        let mut zones = Vec::new();
        let mut visit = |literal: &PropertiesLiteral| {
            if let PropertyMatchValue::DateRange(range) = &literal.value {
                zones.push(
                    range
                        .whole_days_in
                        .as_ref()
                        .map(|zone| zone.as_str().to_owned()),
                );
            }
        };
        fn walk<T>(expr: &Expr<T>, visit: &mut impl FnMut(&T)) {
            match expr {
                Expr::And(a, b) | Expr::Or(a, b) => {
                    walk(a, visit);
                    walk(b, visit);
                }
                Expr::Not(a) => walk(a, visit),
                Expr::Literal(literal) => visit(literal),
            }
        }
        walk(filter.properties_filter.as_deref().unwrap(), &mut visit);
        walk(filter.document_filter.as_deref().unwrap(), &mut |literal| {
            if let DocumentLiteral::Property(literal) = literal {
                visit(literal);
            }
        });
        zones
    };

    let los_angeles = WholeDayZone::new("America/Los_Angeles").unwrap();
    let stamped = filter.clone().with_whole_days_in(Some(&los_angeles));
    assert_eq!(
        zones(&stamped),
        vec![Some("America/Los_Angeles".to_owned()); 3]
    );
    assert_matches!(
        stamped.properties_filter.as_deref(),
        Some(Expr::And(_, not)) if matches!(not.as_ref(), Expr::Not(or) if matches!(or.as_ref(), Expr::Or(_, kept) if matches!(kept.as_ref(), Expr::Literal(PropertiesLiteral { value: PropertyMatchValue::SelectOption(_), .. }))))
    );
    assert_eq!(zones(&stamped.with_whole_days_in(None)), vec![None; 3]);
}

#[test]
fn initiative_due_bounds_take_the_viewer_zone_and_serialize_as_the_bare_instant() {
    use initiative::{DueBound, InitiativeLiteral};
    use properties::WholeDayZone;
    let at: chrono::DateTime<chrono::Utc> = "2026-02-10T07:59:59.999Z".parse().unwrap();
    let filter = EntityFilterAst {
        initiative_filter: Some(Arc::new(Expr::and(
            Expr::val(InitiativeLiteral::DueBefore(at.into())),
            Expr::val(InitiativeLiteral::NameContains("launch".into())),
        ))),
        ..EntityFilterAst::default()
    };
    let los_angeles = WholeDayZone::new("America/Los_Angeles").unwrap();
    let stamped = filter.with_whole_days_in(Some(&los_angeles));
    assert_matches!(
        stamped.initiative_filter.as_deref(),
        Some(Expr::And(due, name)) if matches!(
            due.as_ref(),
            Expr::Literal(InitiativeLiteral::DueBefore(DueBound { at: bound, whole_days_in: Some(zone) }))
                if *bound == at && zone.as_str() == "America/Los_Angeles"
        ) && matches!(name.as_ref(), Expr::Literal(InitiativeLiteral::NameContains(_)))
    );

    let literal = InitiativeLiteral::DueBefore(DueBound {
        at,
        whole_days_in: Some(los_angeles),
    });
    let serialized = serde_json::to_value(&literal).unwrap();
    assert_eq!(serialized, json!({"DueBefore": "2026-02-10T07:59:59.999Z"}));
    assert_matches!(
        serde_json::from_value::<InitiativeLiteral>(serialized).unwrap(),
        InitiativeLiteral::DueBefore(DueBound { at: read, whole_days_in: None }) if read == at
    );
}

#[test]
fn crm_scope_helpers_recognize_and_strip_balanced_or_trees() {
    use crate::ast::email::{EmailLiteral, expand_crm_scope, require_crm_scope, without_crm_scope};

    fn collect_or_leaves(expr: &Expr<EmailLiteral>, out: &mut Vec<Expr<EmailLiteral>>) {
        match expr {
            Expr::Or(left, right) => {
                collect_or_leaves(left, out);
                collect_or_leaves(right, out);
            }
            other => out.push(other.clone()),
        }
    }

    fn join_balanced_or(leaves: &[Expr<EmailLiteral>]) -> Expr<EmailLiteral> {
        if leaves.len() == 1 {
            return leaves[0].clone();
        }
        let middle = leaves.len().div_ceil(2);
        Expr::or(
            join_balanced_or(&leaves[..middle]),
            join_balanced_or(&leaves[middle..]),
        )
    }

    let addresses: Vec<String> = (0..50)
        .map(|index| format!("contact-{index}@example.com"))
        .collect();
    let (scope_tree, scope) = expand_crm_scope(Vec::new(), addresses).unwrap().unwrap();
    let mut leaves = Vec::new();
    collect_or_leaves(&scope_tree, &mut leaves);
    let balanced_scope_tree = join_balanced_or(&leaves);

    // `require_crm_scope` recognizes the balanced OR tree instead of ANDing a duplicate copy.
    let balanced_arc = Arc::new(balanced_scope_tree.clone());
    let checked = require_crm_scope(Some(balanced_arc.clone()), &scope)
        .unwrap()
        .unwrap();
    assert!(Arc::ptr_eq(&checked, &balanced_arc));

    // `without_crm_scope` strips both left-nested and balanced scope trees, leaving caller terms.
    assert!(
        without_crm_scope(Some(&scope_tree), &scope)
            .unwrap()
            .is_none()
    );
    assert!(
        without_crm_scope(Some(&balanced_scope_tree), &scope)
            .unwrap()
            .is_none()
    );

    let owner = Uuid::from_u128(0x11);
    let caller = Expr::and(
        Expr::val(EmailLiteral::Importance(true)),
        Expr::val(EmailLiteral::Owner(owner)),
    );
    let combined = Expr::and(caller.clone(), balanced_scope_tree);
    let stripped = without_crm_scope(Some(&combined), &scope).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(stripped.as_ref()).unwrap(),
        serde_json::to_value(&caller).unwrap()
    );

    // Non-scope predicates such as nil-thread exclusions remain untouched.
    let excluded = Expr::val(EmailLiteral::ThreadId(Uuid::nil()));
    let kept = without_crm_scope(Some(&excluded), &scope).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(kept.as_ref()).unwrap(),
        serde_json::to_value(&excluded).unwrap()
    );
}

#[test]
fn without_crm_scope_removes_only_one_scope_conjunct_preserving_identical_caller_predicate() {
    use crate::ast::email::{EmailLiteral, expand_crm_scope, without_crm_scope};

    let (scope_tree, scope) = expand_crm_scope(vec!["acme.example.com".to_string()], Vec::new())
        .unwrap()
        .unwrap();

    // Caller supplies an identical domain predicate alongside the CRM scope tree.
    let caller_plus_scope = Expr::and(scope_tree.clone(), scope_tree.clone());
    let stripped = without_crm_scope(Some(&caller_plus_scope), &scope)
        .unwrap()
        .expect("caller's own identical domain predicate must survive");
    assert_eq!(
        serde_json::to_value(stripped.as_ref()).unwrap(),
        serde_json::to_value(&scope_tree).unwrap()
    );

    // Nested caller tree `(Importance(true) AND caller_domain_tree) AND crm_scope_tree`.
    let nested_caller = Expr::and(
        Expr::val(EmailLiteral::Importance(true)),
        scope_tree.clone(),
    );
    let nested_plus_scope = Expr::and(nested_caller.clone(), scope_tree);
    let nested_stripped = without_crm_scope(Some(&nested_plus_scope), &scope)
        .unwrap()
        .expect("nested caller tree with identical domain predicate must survive");
    assert_eq!(
        serde_json::to_value(nested_stripped.as_ref()).unwrap(),
        serde_json::to_value(&nested_caller).unwrap()
    );
}

#[test]
fn extract_wanted_thread_ids_preserves_every_id_above_ten_thousand_including_lowest_uuid() {
    use crate::ast::email::{EmailLiteral, extract_wanted_thread_ids};

    fn balanced_ids(ids: &[Uuid]) -> Expr<EmailLiteral> {
        match ids {
            [only] => Expr::Literal(EmailLiteral::ThreadId(*only)),
            _ => {
                let (left, right) = ids.split_at(ids.len() / 2);
                Expr::or(balanced_ids(left), balanced_ids(right))
            }
        }
    }

    let ids: Vec<Uuid> = (1..=10_005).map(Uuid::from_u128).collect();
    let expr = Expr::and(
        balanced_ids(&ids),
        Expr::val(EmailLiteral::Shared(crate::SharedEmailFilter::Include)),
    );
    let (extracted, rest) =
        extract_wanted_thread_ids(&expr).expect("extracts top-level ThreadId set");

    assert_eq!(
        extracted.len(),
        10_005,
        "must not silently drop thread ids when a record has > 10,000 linked threads"
    );
    assert!(
        extracted.contains(&Uuid::from_u128(1)),
        "lowest UUID (which may be the newest thread by timestamp) must not be dropped"
    );
    assert!(rest.is_some());
}

#[test]
fn option_group_literals_round_trip_and_reject_non_group_names() {
    use super::properties::{PropertiesLiteral, PropertyMatchValue};

    let literal: PropertiesLiteral = serde_json::from_value(serde_json::json!({
        "pd": "00000001-0000-0000-0000-000000000002",
        "et": "TASK",
        "v": { "og": "completed" }
    }))
    .unwrap();
    let PropertyMatchValue::OptionGroup(group) = &literal.value else {
        panic!("expected an option group, got {:?}", literal.value);
    };
    assert_eq!(group.as_str(), "completed");
    assert_eq!(
        serde_json::to_value(&literal.value).unwrap(),
        serde_json::json!({ "og": "completed" })
    );

    for bad in ["", "Completed", "done'; --", "in progress"] {
        let parsed = serde_json::from_value::<PropertyMatchValue>(serde_json::json!({ "og": bad }));
        assert!(parsed.is_err(), "{bad:?} should be rejected");
    }
}

#[derive(Debug, Deserialize)]
struct RangedDocumentTree {
    #[serde(default, deserialize_with = "date::deserialize_date_range_tree")]
    df: LiteralTree<DocumentLiteral>,
}

fn ranged_document_tree(df: serde_json::Value) -> Expr<DocumentLiteral> {
    let parsed: RangedDocumentTree = serde_json::from_value(json!({ "df": df })).unwrap();
    parsed.df.unwrap().as_ref().clone()
}

#[test]
fn a_date_range_map_expands_to_an_and_of_single_comparators() {
    use chrono::{DateTime, Utc};
    use date::DateLiteral;

    let start: DateTime<Utc> = "2026-12-11T00:00:00Z".parse().unwrap();
    let end: DateTime<Utc> = "2026-12-12T00:00:00Z".parse().unwrap();
    let range = json!({ "l": { "ua": { "gte": start, "lt": end } } });

    // A plain `Expr` parse refuses the map: the date literal is single-key.
    let plain = serde_json::from_value::<Expr<DocumentLiteral>>(range.clone()).unwrap_err();
    assert!(plain.to_string().contains("expected map with a single key"));

    let tree = ranged_document_tree(json!({ "&": [{ "l": { "dst": "task" } }, range] }));
    assert_matches!(tree, Expr::And(task, bounds) => {
        assert_matches!(*task, Expr::Literal(DocumentLiteral::SubType(_)));
        assert_matches!(*bounds, Expr::And(lower, upper) => {
            assert_matches!(*lower, Expr::Literal(DocumentLiteral::UpdatedAt(DateLiteral::GreaterThanOrEqual(at))) => assert_eq!(at, start));
            assert_matches!(*upper, Expr::Literal(DocumentLiteral::UpdatedAt(DateLiteral::LessThan(at))) => assert_eq!(at, end));
        });
    });
}

#[test]
fn a_single_comparator_date_literal_parses_unchanged() {
    use date::DateLiteral;

    let tree = ranged_document_tree(json!({
        "!": { "l": { "ca": { "lte": "2026-12-11T00:00:00Z" } } }
    }));
    assert_matches!(tree, Expr::Not(inner) => {
        assert_matches!(*inner, Expr::Literal(DocumentLiteral::CreatedAt(DateLiteral::LessThanOrEqual(_))));
    });
}

#[test]
fn a_date_map_with_an_unknown_comparator_still_fails() {
    let parsed = serde_json::from_value::<RangedDocumentTree>(json!({
        "df": { "l": { "ua": { "gte": "2026-12-11T00:00:00Z", "before": "2026-12-12T00:00:00Z" } } }
    }));
    assert!(parsed.is_err());
}

#[test]
fn an_absent_tree_stays_empty() {
    let parsed: RangedDocumentTree = serde_json::from_value(json!({})).unwrap();
    assert!(parsed.df.is_none());
}

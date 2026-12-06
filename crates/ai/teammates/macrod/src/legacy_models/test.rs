use super::*;
use agent_client_protocol::schema::v1::{SessionConfigKind, SetSessionConfigOptionResponse};
use serde_json::json;

#[test]
fn a_legacy_catalog_becomes_the_model_option() {
    // A `session/new` answer from an agent that predates config options.
    let mut result = json!({
        "sessionId": "acp-1",
        "models": {
            "availableModels": [
                {"modelId": "custom:fast", "name": "Fast", "description": "Quick answers"},
                {"modelId": "custom:good", "name": "Good"}
            ],
            "currentModelId": "custom:good"
        },
        "modes": {"availableModes": [{"id": "default", "name": "Default"}], "currentModeId": "default"}
    });

    assert!(add_model_option(&mut result));

    assert_eq!(
        result["configOptions"],
        json!([{
            "id": "model",
            "name": "Model",
            "category": "model",
            "type": "select",
            "currentValue": "custom:good",
            "options": [
                {"value": "custom:fast", "name": "Fast", "description": "Quick answers"},
                {"value": "custom:good", "name": "Good"}
            ]
        }])
    );
}

#[test]
fn an_unlisted_current_model_is_offered_first() {
    let mut result = json!({
        "sessionId": "acp-1",
        "configOptions": null,
        "models": {
            "availableModels": [{"modelId": "custom:fast", "name": "Fast"}],
            "currentModelId": "custom:retired"
        }
    });

    assert!(add_model_option(&mut result));

    let option = &result["configOptions"][0];
    assert_eq!(option["currentValue"], "custom:retired");
    assert_eq!(
        option["options"],
        json!([
            {"value": "custom:retired", "name": "custom:retired"},
            {"value": "custom:fast", "name": "Fast"}
        ])
    );
}

#[test]
fn an_advertised_model_option_is_left_alone() {
    // Newer agents send both; their own option wins.
    let advertised = json!({
        "sessionId": "acp-1",
        "configOptions": [{
            "id": "model", "name": "Model", "category": "model", "type": "select",
            "currentValue": "auto:fast", "options": [{"value": "auto:fast", "name": "Auto · fast"}]
        }],
        "models": {
            "availableModels": [{"modelId": "auto:fast", "name": "Auto · fast"}],
            "currentModelId": "auto:fast"
        }
    });
    let mut result = advertised.clone();

    assert!(!add_model_option(&mut result));
    assert_eq!(result, advertised);

    let mut no_catalog = json!({"sessionId": "acp-1", "models": {"availableModels": []}});
    assert!(!add_model_option(&mut no_catalog));
    assert_eq!(
        no_catalog,
        json!({"sessionId": "acp-1", "models": {"availableModels": []}})
    );
}

#[test]
fn a_model_change_reaches_a_legacy_agent_as_set_model() {
    let mut legacy_models = LegacyModels::default();
    let mut open = json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {"cwd": "/home/operator/code", "mcpServers": []}
    });
    legacy_models.outbound(&mut open);
    let mut opened = json!({"jsonrpc": "2.0", "id": 1, "result": {
        "sessionId": "acp-1",
        "models": {
            "availableModels": [
                {"modelId": "custom:fast", "name": "Fast"},
                {"modelId": "custom:good", "name": "Good"}
            ],
            "currentModelId": "custom:fast"
        }
    }});
    assert!(legacy_models.inbound(&mut opened));

    let mut change = json!({
        "jsonrpc": "2.0", "id": 2, "method": "session/set_config_option",
        "params": {
            "sessionId": "acp-1", "configId": "model", "value": "custom:good",
            "_meta": {"traceparent": "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01"}
        }
    });
    legacy_models.outbound(&mut change);

    assert_eq!(
        change,
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "session/set_model",
            "params": {
                "sessionId": "acp-1", "modelId": "custom:good",
                "_meta": {"traceparent": "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01"}
            }
        })
    );

    // The agent's empty answer becomes the one Macro waits for: every option,
    // with the model it asked for selected.
    let mut changed = json!({"jsonrpc": "2.0", "id": 2, "result": {}});
    assert!(legacy_models.inbound(&mut changed));
    let response: SetSessionConfigOptionResponse =
        serde_json::from_value(changed["result"].clone()).expect("a config option answer");
    let [model] = response.config_options.as_slice() else {
        panic!("expected only the model option, got {changed}");
    };
    let SessionConfigKind::Select(select) = &model.kind else {
        panic!("expected a select, got {changed}");
    };
    assert_eq!(model.id.to_string(), "model");
    assert_eq!(select.current_value.to_string(), "custom:good");
}

#[test]
fn a_refused_model_change_reaches_macro_as_the_agent_sent_it() {
    let mut legacy_models = LegacyModels::default();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {"cwd": "/home/operator/code", "mcpServers": []}
    }));
    legacy_models.inbound(&mut json!({"jsonrpc": "2.0", "id": 1, "result": {
        "sessionId": "acp-1",
        "models": {"availableModels": [{"modelId": "custom:fast", "name": "Fast"}]}
    }}));
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 2, "method": "session/set_config_option",
        "params": {"sessionId": "acp-1", "configId": "model", "value": "custom:gone"}
    }));
    let refusal =
        json!({"jsonrpc": "2.0", "id": 2, "error": {"code": -32602, "message": "Unknown model"}});
    let mut answer = refusal.clone();

    assert!(!legacy_models.inbound(&mut answer));
    assert_eq!(answer, refusal);
}

#[test]
fn a_loaded_session_is_followed_by_the_id_it_was_loaded_with() {
    let mut legacy_models = LegacyModels::default();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/load",
        "params": {"sessionId": "acp-7", "cwd": "/home/operator/code", "mcpServers": []}
    }));
    // A load answer carries no session id.
    let mut loaded = json!({"jsonrpc": "2.0", "id": 1, "result": {
        "models": {"availableModels": [{"modelId": "custom:fast", "name": "Fast"}]}
    }});
    assert!(legacy_models.inbound(&mut loaded));
    assert_eq!(loaded["result"]["configOptions"][0]["id"], "model");

    let mut change = json!({
        "jsonrpc": "2.0", "id": 2, "method": "session/set_config_option",
        "params": {"sessionId": "acp-7", "configId": "model", "value": "custom:fast"}
    });
    legacy_models.outbound(&mut change);

    assert_eq!(change["method"], "session/set_model");
}

#[test]
fn a_session_with_its_own_model_option_passes_through() {
    let mut legacy_models = LegacyModels::default();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {"cwd": "/home/operator/code", "mcpServers": []}
    }));
    let mut opened = json!({"jsonrpc": "2.0", "id": 1, "result": {
        "sessionId": "acp-1",
        "configOptions": [{
            "id": "model", "name": "Model", "type": "select",
            "currentValue": "fast", "options": [{"value": "fast", "name": "Fast"}]
        }]
    }});
    assert!(!legacy_models.inbound(&mut opened));

    let change = json!({
        "jsonrpc": "2.0", "id": 2, "method": "session/set_config_option",
        "params": {"sessionId": "acp-1", "configId": "model", "value": "fast"}
    });
    let mut sent = change.clone();
    legacy_models.outbound(&mut sent);

    assert_eq!(sent, change);
}

#[test]
fn other_option_answers_keep_the_added_model_option() {
    let mut legacy_models = LegacyModels::default();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {"cwd": "/home/operator/code", "mcpServers": []}
    }));
    legacy_models.inbound(&mut json!({"jsonrpc": "2.0", "id": 1, "result": {
        "sessionId": "acp-1",
        "configOptions": [{
            "id": "effort", "name": "Effort", "type": "select",
            "currentValue": "low", "options": [{"value": "low", "name": "Low"}, {"value": "high", "name": "High"}]
        }],
        "models": {"availableModels": [{"modelId": "custom:fast", "name": "Fast"}]}
    }}));
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 2, "method": "session/set_config_option",
        "params": {"sessionId": "acp-1", "configId": "effort", "value": "high"}
    }));

    // The agent lists only the options it knows.
    let mut changed = json!({"jsonrpc": "2.0", "id": 2, "result": {"configOptions": [{
        "id": "effort", "name": "Effort", "type": "select",
        "currentValue": "high", "options": [{"value": "low", "name": "Low"}, {"value": "high", "name": "High"}]
    }]}});
    assert!(legacy_models.inbound(&mut changed));

    let ids: Vec<&str> = changed["result"]["configOptions"]
        .as_array()
        .expect("config options")
        .iter()
        .filter_map(|option| option["id"].as_str())
        .collect();
    assert_eq!(ids, ["effort", "model"]);
}

#[test]
fn a_config_option_update_keeps_the_added_model_option() {
    let mut legacy_models = LegacyModels::default();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {"cwd": "/home/operator/code", "mcpServers": []}
    }));
    legacy_models.inbound(&mut json!({"jsonrpc": "2.0", "id": 1, "result": {
        "sessionId": "acp-1",
        "models": {"availableModels": [{"modelId": "custom:fast", "name": "Fast"}]}
    }}));
    let mut update = json!({"jsonrpc": "2.0", "method": "session/update", "params": {
        "sessionId": "acp-1",
        "update": {"sessionUpdate": "config_option_update", "configOptions": []}
    }});

    assert!(legacy_models.inbound(&mut update));

    assert_eq!(
        update["params"]["update"]["configOptions"][0]["id"],
        "model"
    );
    let chunk = json!({"jsonrpc": "2.0", "method": "session/update", "params": {
        "sessionId": "acp-1",
        "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "hi"}}
    }});
    let mut passed = chunk.clone();
    assert!(!legacy_models.inbound(&mut passed));
    assert_eq!(passed, chunk);
}

/// A legacy session `acp-1`, opened through `models` by request 1.
fn opened_legacy_session() -> LegacyModels {
    let mut legacy_models = LegacyModels::default();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {"cwd": "/home/operator/code", "mcpServers": []}
    }));
    let mut opened = json!({"jsonrpc": "2.0", "id": 1, "result": {
        "sessionId": "acp-1",
        "models": {
            "availableModels": [
                {"modelId": "custom:fast", "name": "Fast"},
                {"modelId": "custom:good", "name": "Good"}
            ],
            "currentModelId": "custom:fast"
        }
    }});
    assert!(legacy_models.inbound(&mut opened));
    legacy_models
}

#[test]
fn a_model_change_on_a_session_the_agent_lost_is_not_confirmed() {
    let mut legacy_models = opened_legacy_session();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": "set-2", "method": "session/set_config_option",
        "params": {"sessionId": "acp-1", "configId": "model", "value": "custom:good"}
    }));
    // The agent answers `null` for a session it does not know.
    let lost = json!({"jsonrpc": "2.0", "id": "set-2", "result": null});
    let mut answer = lost.clone();

    assert!(!legacy_models.inbound(&mut answer));
    assert_eq!(answer, lost);
}

#[test]
fn a_reopened_session_without_a_catalog_keeps_its_model_option() {
    let mut legacy_models = opened_legacy_session();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 2, "method": "session/set_config_option",
        "params": {"sessionId": "acp-1", "configId": "model", "value": "custom:good"}
    }));
    legacy_models.inbound(&mut json!({"jsonrpc": "2.0", "id": 2, "result": {}}));
    // Macro resumes the live session, and this time the agent lists no models.
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 3, "method": "session/resume",
        "params": {"sessionId": "acp-1", "cwd": "/home/operator/code", "mcpServers": []}
    }));
    let mut resumed = json!({"jsonrpc": "2.0", "id": 3, "result": {"configOptions": []}});

    assert!(legacy_models.inbound(&mut resumed));
    assert_eq!(
        resumed["result"]["configOptions"][0]["currentValue"],
        "custom:good"
    );

    let mut change = json!({
        "jsonrpc": "2.0", "id": 4, "method": "session/set_config_option",
        "params": {"sessionId": "acp-1", "configId": "model", "value": "custom:fast"}
    });
    legacy_models.outbound(&mut change);
    assert_eq!(change["method"], "session/set_model");
}

#[test]
fn an_agent_that_starts_listing_its_own_model_option_is_left_alone() {
    let mut legacy_models = opened_legacy_session();
    let own = json!([{
        "id": "model", "name": "Model", "type": "select",
        "currentValue": "custom:fast", "options": [{"value": "custom:fast", "name": "Fast"}]
    }]);
    let mut update = json!({"jsonrpc": "2.0", "method": "session/update", "params": {
        "sessionId": "acp-1",
        "update": {"sessionUpdate": "config_option_update", "configOptions": own.clone()}
    }});

    assert!(!legacy_models.inbound(&mut update));
    assert_eq!(update["params"]["update"]["configOptions"], own);

    let change = json!({
        "jsonrpc": "2.0", "id": 2, "method": "session/set_config_option",
        "params": {"sessionId": "acp-1", "configId": "model", "value": "custom:fast"}
    });
    let mut sent = change.clone();
    legacy_models.outbound(&mut sent);
    assert_eq!(sent, change);
}

#[test]
fn sessions_with_the_same_catalog_share_it() {
    let mut legacy_models = opened_legacy_session();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": "open-2", "method": "session/new",
        "params": {"cwd": "/home/operator/code", "mcpServers": []}
    }));
    assert!(
        legacy_models.inbound(&mut json!({"jsonrpc": "2.0", "id": "open-2", "result": {
            "sessionId": "acp-2",
            "models": {
                "availableModels": [
                    {"modelId": "custom:fast", "name": "Fast"},
                    {"modelId": "custom:good", "name": "Good"}
                ],
                "currentModelId": "custom:good"
            }
        }}))
    );

    let first = &legacy_models.sessions["acp-1"];
    let second = &legacy_models.sessions["acp-2"];
    assert!(Arc::ptr_eq(&first.catalog, &second.catalog));
    assert_eq!(first.model_option()["currentValue"], "custom:fast");
    assert_eq!(second.model_option()["currentValue"], "custom:good");
}

#[test]
fn ids_of_another_type_are_other_requests() {
    let mut legacy_models = LegacyModels::default();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {"cwd": "/home/operator/code", "mcpServers": []}
    }));
    // `"1"` is not the request `1`.
    let other = json!({"jsonrpc": "2.0", "id": "1", "result": {
        "sessionId": "acp-1",
        "models": {"availableModels": [{"modelId": "custom:fast", "name": "Fast"}]}
    }});
    let mut answer = other.clone();

    assert!(!legacy_models.inbound(&mut answer));
    assert_eq!(answer, other);
}

#[test]
fn a_reload_that_lists_no_options_keeps_the_sessions_options() {
    let mut legacy_models = opened_legacy_session();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 2, "method": "session/load",
        "params": {"sessionId": "acp-1", "cwd": "/home/operator/code", "mcpServers": []}
    }));
    let mut loaded = json!({"jsonrpc": "2.0", "id": 2, "result": {}});

    assert!(legacy_models.inbound(&mut loaded));
    let options = loaded["result"]["configOptions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(options.len(), 1);
    assert_eq!(options[0]["id"], "model");
    assert_eq!(options[0]["currentValue"], "custom:fast");
}

#[test]
fn a_reload_with_a_catalog_and_no_options_keeps_the_other_options() {
    let effort = json!({
        "id": "effort", "name": "Effort", "type": "select",
        "currentValue": "high", "options": [{"value": "high", "name": "High"}]
    });
    let catalog = json!({
        "availableModels": [{"modelId": "custom:fast", "name": "Fast"}],
        "currentModelId": "custom:fast"
    });
    let mut legacy_models = LegacyModels::default();
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {"cwd": "/home/operator/code", "mcpServers": []}
    }));
    assert!(
        legacy_models.inbound(&mut json!({"jsonrpc": "2.0", "id": 1, "result": {
            "sessionId": "acp-1", "configOptions": [effort.clone()], "models": catalog.clone()
        }}))
    );
    legacy_models.outbound(&mut json!({
        "jsonrpc": "2.0", "id": 2, "method": "session/load",
        "params": {"sessionId": "acp-1", "cwd": "/home/operator/code", "mcpServers": []}
    }));
    let mut loaded = json!({"jsonrpc": "2.0", "id": 2, "result": {"models": catalog}});

    assert!(legacy_models.inbound(&mut loaded));
    let options = loaded["result"]["configOptions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(options.len(), 2);
    assert_eq!(options[0], effort);
    assert_eq!(options[1]["id"], "model");
}

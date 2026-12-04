//! ACP agents that predate session config options advertise their models in
//! the unstable `models` field of a session's opening answer
//! (`availableModels`, `currentModelId`) and switch them with
//! `session/set_model`. Macro reads and sets a model only through the `model`
//! config option, so to Macro such an agent has no models, and a session
//! started with one stops because the agent never confirms it.
//!
//! For a session whose agent advertises its models only the old way, the
//! bridge adds a `model` option built from that catalog to what the agent
//! says, and sends Macro's `session/set_config_option` for it to the agent as
//! `session/set_model`. Agents that advertise a `model` option pass through
//! untouched.

use std::collections::HashMap;

use agent_client_protocol::schema::v1::{
    SessionConfigOption, SessionConfigOptionCategory, SessionConfigSelectOption,
    SessionConfigValueId,
};
use agent_runtime_protocol::domain::action::MODEL_CONFIG_ID;
use serde::Deserialize;
use serde_json::Value;

#[cfg(test)]
mod test;

/// The unstable `models` field of a `session/new`, `session/load`,
/// `session/resume` or `session/fork` answer. The ACP schema this crate
/// builds against no longer carries it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelCatalog {
    available_models: Vec<CatalogModel>,
    current_model_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogModel {
    model_id: String,
    name: String,
    description: Option<String>,
}

/// Add a `model` config option, built from the legacy `models` catalog, to a
/// session's opening answer that advertises no such option itself. Whether
/// it added one.
pub(crate) fn add_model_option(result: &mut Value) -> bool {
    let Some(answer) = result.as_object_mut() else {
        return false;
    };
    let Some(option) = answer.get("models").and_then(catalog_option) else {
        return false;
    };

    let options = answer
        .entry("configOptions")
        .or_insert_with(|| Value::Array(Vec::new()));
    if options.is_null() {
        *options = Value::Array(Vec::new());
    }
    let Some(options) = options.as_array_mut() else {
        return false;
    };
    if options.iter().any(is_model_option) {
        return false;
    }
    options.push(option);
    true
}

/// The `model` select for a catalog: its current model, or the first when it
/// names none it lists. `None` for an empty or malformed catalog.
fn catalog_option(models: &Value) -> Option<Value> {
    let catalog = ModelCatalog::deserialize(models).ok()?;
    let first = catalog.available_models.first()?.model_id.clone();
    let current = catalog
        .current_model_id
        .filter(|current| {
            catalog
                .available_models
                .iter()
                .any(|model| model.model_id == *current)
        })
        .unwrap_or(first);
    let choices: Vec<SessionConfigSelectOption> = catalog
        .available_models
        .into_iter()
        .map(|model| {
            SessionConfigSelectOption::new(SessionConfigValueId::new(model.model_id), model.name)
                .description(model.description)
        })
        .collect();
    let option = SessionConfigOption::select(
        MODEL_CONFIG_ID,
        "Model",
        SessionConfigValueId::new(current),
        choices,
    )
    .category(SessionConfigOptionCategory::Model);
    serde_json::to_value(option).ok()
}

fn is_model_option(option: &Value) -> bool {
    option.get("id").and_then(Value::as_str) == Some(MODEL_CONFIG_ID)
}

/// Translates model selection for the sessions of one agent process, whose
/// messages are followed by request id until the agent answers them.
#[derive(Debug, Default)]
pub(crate) struct LegacyModels {
    /// Requests that open a session, by request id, with the session they
    /// name (`session/load` and `session/resume` answers carry no id).
    opening: HashMap<String, Option<String>>,
    /// The config options Macro was last told, by ACP session id, for each
    /// session whose `model` option the bridge added.
    sessions: HashMap<String, Vec<Value>>,
    /// Config option changes on those sessions, by request id.
    changing: HashMap<String, Change>,
}

#[derive(Debug)]
enum Change {
    /// The model, sent to the agent as `session/set_model`.
    Model { session: String, model: String },
    /// Another option, which the agent answers without the added `model`.
    Other { session: String },
}

impl LegacyModels {
    /// Observe a message on its way to the agent, turning a model change on a
    /// session with a legacy catalog into `session/set_model`.
    pub(crate) fn outbound(&mut self, message: &mut Value) {
        let Some(id) = request_id(message) else {
            return;
        };
        let method = message.get("method").and_then(Value::as_str);
        let session = message
            .pointer("/params/sessionId")
            .and_then(Value::as_str)
            .map(str::to_owned);

        match method {
            Some("session/new" | "session/load" | "session/resume" | "session/fork") => {
                self.opening.insert(id, session);
            }
            Some("session/set_config_option") => {
                let Some(session) = session.filter(|session| self.sessions.contains_key(session))
                else {
                    return;
                };
                let config_id = message.pointer("/params/configId").and_then(Value::as_str);
                let model = message
                    .pointer("/params/value")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let Some(model) = model.filter(|_| config_id == Some(MODEL_CONFIG_ID)) else {
                    self.changing.insert(id, Change::Other { session });
                    return;
                };

                let mut params = serde_json::json!({"sessionId": session, "modelId": model});
                if let Some(meta) = message.pointer("/params/_meta") {
                    params["_meta"] = meta.clone();
                }
                message["method"] = Value::from("session/set_model");
                message["params"] = params;
                self.changing.insert(id, Change::Model { session, model });
            }
            _ => {}
        }
    }

    /// Observe a message from the agent: add the `model` option to a legacy
    /// catalog's session, and answer a translated model change the way
    /// `session/set_config_option` is answered. Whether it changed the
    /// message.
    pub(crate) fn inbound(&mut self, message: &mut Value) -> bool {
        if message.get("method").is_some() {
            return self.keep_model_in_update(message);
        }
        if self.opening.is_empty() && self.changing.is_empty() {
            return false;
        }
        let Some(id) = message
            .get("id")
            .filter(|id| !id.is_null())
            .map(Value::to_string)
        else {
            return false;
        };

        if let Some(named) = self.opening.remove(&id) {
            let Some(result) = message.get_mut("result") else {
                return false;
            };
            let session = result
                .get("sessionId")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or(named);
            let Some(session) = session else {
                return false;
            };
            if !add_model_option(result) {
                self.sessions.remove(&session);
                return false;
            }
            self.sessions.insert(session, config_options(result));
            return true;
        }

        let Some(change) = self.changing.remove(&id) else {
            return false;
        };
        // A refusal goes to Macro as the agent sent it.
        let Some(result) = message.get_mut("result") else {
            return false;
        };
        match change {
            Change::Model { session, model } => {
                let Some(options) = self.sessions.get_mut(&session) else {
                    return false;
                };
                if let Some(option) = options.iter_mut().find(|option| is_model_option(option)) {
                    option["currentValue"] = Value::from(model);
                }
                *result = serde_json::json!({"configOptions": options.clone()});
                true
            }
            Change::Other { session } => self.keep_model_option(&session, result),
        }
    }

    /// A `config_option_update` lists every option, so it must keep the added
    /// `model` option too.
    fn keep_model_in_update(&mut self, message: &mut Value) -> bool {
        // Every streamed chunk passes here: settle most without allocating.
        if self.sessions.is_empty()
            || message.get("method").and_then(Value::as_str) != Some("session/update")
            || message
                .pointer("/params/update/sessionUpdate")
                .and_then(Value::as_str)
                != Some("config_option_update")
        {
            return false;
        }
        let Some(params) = message.get_mut("params") else {
            return false;
        };
        let Some(session) = params
            .get("sessionId")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return false;
        };
        let Some(update) = params.get_mut("update") else {
            return false;
        };
        self.keep_model_option(&session, update)
    }

    /// Put the session's added `model` option back into `holder`'s
    /// `configOptions` when the agent left it out, and remember the result.
    /// Whether it put it back.
    fn keep_model_option(&mut self, session: &str, holder: &mut Value) -> bool {
        let Some(known) = self.sessions.get_mut(session) else {
            return false;
        };
        let Some(options) = holder
            .get_mut("configOptions")
            .and_then(Value::as_array_mut)
        else {
            return false;
        };

        let mut added = false;
        if !options.iter().any(is_model_option)
            && let Some(model) = known.iter().find(|option| is_model_option(option))
        {
            options.push(model.clone());
            added = true;
        }
        *known = options.clone();
        added
    }
}

/// The id of a request, as text; `None` for notifications and responses.
fn request_id(message: &Value) -> Option<String> {
    message.get("method")?;
    message
        .get("id")
        .filter(|id| !id.is_null())
        .map(Value::to_string)
}

fn config_options(result: &Value) -> Vec<Value> {
    result
        .get("configOptions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

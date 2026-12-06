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
use std::sync::Arc;

use agent_client_protocol::schema::v1::{
    SessionConfigOption, SessionConfigOptionCategory, SessionConfigSelectOption,
    SessionConfigValueId,
};
use agent_runtime_protocol::domain::action::MODEL_CONFIG_ID;
use serde::Deserialize;
use serde_json::{Map, Value};

#[cfg(test)]
mod test;

const CONFIG_OPTIONS: &str = "configOptions";
const CURRENT_VALUE: &str = "currentValue";

/// The unstable `models` field of a `session/new`, `session/load` or
/// `session/resume` answer. The ACP schema this crate builds against no
/// longer carries it.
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

/// What a session's opening answer says about its models.
enum Advertised {
    /// A `model` config option of the agent's own.
    Own,
    /// Only a legacy catalog, as the `model` select built from it.
    Legacy(Value),
    /// Neither.
    Nothing,
}

fn advertised(result: &Value) -> Advertised {
    let options = result.get(CONFIG_OPTIONS).and_then(Value::as_array);
    if options.is_some_and(|options| options.iter().any(is_model_option)) {
        return Advertised::Own;
    }
    match result.get("models").and_then(catalog_option) {
        Some(option) => Advertised::Legacy(option),
        None => Advertised::Nothing,
    }
}

/// Add a `model` config option, built from the legacy `models` catalog, to a
/// session's opening answer that advertises no such option itself. Whether
/// it added one.
pub(crate) fn add_model_option(result: &mut Value) -> bool {
    match advertised(result) {
        Advertised::Legacy(option) => push_option(result, option),
        Advertised::Own | Advertised::Nothing => false,
    }
}

/// The `model` select for a catalog, its current model selected (offered
/// first when the catalog does not list it), or the first model when it names
/// none. `None` for an empty or malformed catalog.
fn catalog_option(models: &Value) -> Option<Value> {
    let catalog = ModelCatalog::deserialize(models).ok()?;
    let first = catalog.available_models.first()?.model_id.clone();
    let mut choices: Vec<SessionConfigSelectOption> = catalog
        .available_models
        .iter()
        .map(|model| {
            SessionConfigSelectOption::new(
                SessionConfigValueId::new(model.model_id.clone()),
                model.name.clone(),
            )
            .description(model.description.clone())
        })
        .collect();
    let current = match catalog
        .current_model_id
        .filter(|current| !current.is_empty())
    {
        Some(current) => {
            if !catalog
                .available_models
                .iter()
                .any(|model| model.model_id == current)
            {
                choices.insert(
                    0,
                    SessionConfigSelectOption::new(
                        SessionConfigValueId::new(current.clone()),
                        current.clone(),
                    ),
                );
            }
            current
        }
        None => first,
    };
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

/// Append `option` to `holder`'s config options, starting the list when it
/// is missing or null. Whether it did.
fn push_option(holder: &mut Value, option: Value) -> bool {
    let Some(holder) = holder.as_object_mut() else {
        return false;
    };
    let options = holder
        .entry(CONFIG_OPTIONS)
        .or_insert_with(|| Value::Array(Vec::new()));
    if options.is_null() {
        *options = Value::Array(Vec::new());
    }
    let Some(options) = options.as_array_mut() else {
        return false;
    };
    options.push(option);
    true
}

/// Translates model selection for the sessions of one agent process, whose
/// messages are followed by request id until the agent answers them.
#[derive(Debug, Default)]
pub(crate) struct LegacyModels {
    /// Requests that open a session, by request id, with the session they
    /// name (`session/load` and `session/resume` answers carry no id).
    opening: HashMap<String, Option<String>>,
    /// Each session whose `model` option the bridge added, by ACP session id.
    sessions: HashMap<String, LegacySession>,
    /// Config option changes on those sessions, by request id.
    changing: HashMap<String, Change>,
    /// The catalog last seen, shared by the sessions that list the same
    /// models: an agent can list hundreds, and its sessions never close.
    last_catalog: Option<Arc<Value>>,
}

#[derive(Debug)]
struct LegacySession {
    /// The `model` select built from the agent's catalog.
    catalog: Arc<Value>,
    /// The model Macro was last told is selected.
    current: String,
    /// The agent's own options, as it last listed them.
    others: Vec<Value>,
}

impl LegacySession {
    fn model_option(&self) -> Value {
        let mut option = Value::clone(&self.catalog);
        if let Some(option) = option.as_object_mut() {
            option.insert(CURRENT_VALUE.to_owned(), Value::from(self.current.clone()));
        }
        option
    }

    fn options(&self) -> Vec<Value> {
        let mut options = self.others.clone();
        options.push(self.model_option());
        options
    }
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
            Some("session/new" | "session/load" | "session/resume") => {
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
                let Some(request) = message.as_object_mut() else {
                    return;
                };

                let mut params = Map::new();
                params.insert("sessionId".to_owned(), Value::from(session.clone()));
                params.insert("modelId".to_owned(), Value::from(model.clone()));
                if let Some(meta) = request.get("params").and_then(|params| params.get("_meta")) {
                    params.insert("_meta".to_owned(), meta.clone());
                }
                request.insert("method".to_owned(), Value::from("session/set_model"));
                request.insert("params".to_owned(), Value::Object(params));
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
            return self.opened(message, named);
        }
        let Some(change) = self.changing.remove(&id) else {
            return false;
        };
        // A refusal, or an agent that did not find the session (`null`),
        // goes to Macro as the agent sent it.
        let Some(result) = message
            .get_mut("result")
            .filter(|result| result.is_object())
        else {
            if let Change::Model { .. } = change {
                let code = message.pointer("/error/code").and_then(Value::as_i64);
                tracing::warn!(
                    code = ?code,
                    "the agent refused a model change sent as session/set_model"
                );
            }
            return false;
        };
        match change {
            Change::Model { session, model } => {
                let Some(state) = self.sessions.get_mut(&session) else {
                    return false;
                };
                state.current = model;
                let mut answer = Map::new();
                answer.insert(CONFIG_OPTIONS.to_owned(), Value::Array(state.options()));
                *result = Value::Object(answer);
                true
            }
            Change::Other { session } => self.keep_model_option(&session, result),
        }
    }

    /// Follow a session through the answer that opened it: start (or renew)
    /// translating for a legacy catalog, stop for an agent's own `model`
    /// option, and keep the added option when a reopening lists neither.
    fn opened(&mut self, message: &mut Value, named: Option<String>) -> bool {
        let Some(result) = message
            .get_mut("result")
            .filter(|result| result.is_object())
        else {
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

        match advertised(result) {
            Advertised::Legacy(option) => {
                let current = option
                    .get(CURRENT_VALUE)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let models = option
                    .get("options")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                // A reopening that lists no options keeps the ones the session
                // had: Macro reads a `session/load` answer as the whole config.
                let others = match result.get(CONFIG_OPTIONS).and_then(Value::as_array) {
                    Some(options) => options.clone(),
                    None => self
                        .sessions
                        .get(&session)
                        .map(|state| state.others.clone())
                        .unwrap_or_default(),
                };
                let state = LegacySession {
                    catalog: self.share(option),
                    current,
                    others,
                };
                let Some(fields) = result.as_object_mut() else {
                    return false;
                };
                fields.insert(CONFIG_OPTIONS.to_owned(), Value::Array(state.options()));
                tracing::info!(
                    acp_session = %session,
                    models,
                    "the agent lists its models the legacy way; offering them as the model option"
                );
                self.sessions.insert(session, state);
                true
            }
            Advertised::Own => {
                self.sessions.remove(&session);
                false
            }
            // Macro reads a `session/load` answer as the session's whole
            // config, so one that lists no options still gets the ones the
            // session had.
            Advertised::Nothing => match (result.as_object_mut(), self.sessions.get(&session)) {
                (Some(fields), Some(state))
                    if fields.get(CONFIG_OPTIONS).is_none_or(Value::is_null) =>
                {
                    fields.insert(CONFIG_OPTIONS.to_owned(), Value::Array(state.options()));
                    true
                }
                _ => self.keep_model_option(&session, result),
            },
        }
    }

    /// The shared copy of `option`'s catalog.
    fn share(&mut self, option: Value) -> Arc<Value> {
        if let Some(last) = &self.last_catalog
            && last.get("options") == option.get("options")
        {
            return Arc::clone(last);
        }
        let catalog = Arc::new(option);
        self.last_catalog = Some(Arc::clone(&catalog));
        catalog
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

    /// Put the session's added `model` option into the options `holder`
    /// lists, and remember the agent's own. An agent that now lists a `model`
    /// option itself is no longer translated. Whether it changed `holder`.
    fn keep_model_option(&mut self, session: &str, holder: &mut Value) -> bool {
        let Some(options) = holder.get(CONFIG_OPTIONS).and_then(Value::as_array) else {
            return false;
        };
        if options.iter().any(is_model_option) {
            self.sessions.remove(session);
            return false;
        }
        let Some(state) = self.sessions.get_mut(session) else {
            return false;
        };
        state.others = options.clone();
        push_option(holder, state.model_option())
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

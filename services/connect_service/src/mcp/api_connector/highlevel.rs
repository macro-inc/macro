//! The `highlevel` connector's tools over HighLevel's REST API (API v2).
//! Everything but `list_locations` belongs to one sub-account (a "location"):
//! a Location token serves its own, and a Company token (an agency's) serves
//! the one `location_id` names, through a Location token minted from it.

use chrono::DateTime;
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ToolError;
use crate::outbound::{
    google_drive::DriveError,
    highlevel::{HighLevelApi, Resolved, TokenClass, resolve_location, token_class},
};

const UNREADABLE_TOKEN: &str = "HighLevel sent a token Connect can't read; reconnect HighLevel";
const MESSAGE_TYPES: &[&str] = &[
    "SMS",
    "Email",
    "WhatsApp",
    "IG",
    "FB",
    "Custom",
    "Live_Chat",
];
const OPPORTUNITY_STATUSES: &[&str] = &["open", "won", "lost", "abandoned"];

pub fn has_tool(name: &str) -> bool {
    matches!(
        name,
        "list_locations"
            | "search_contacts"
            | "get_contact"
            | "create_contact"
            | "update_contact"
            | "search_conversations"
            | "list_messages"
            | "send_message"
            | "list_calendars"
            | "list_calendar_events"
            | "create_appointment"
            | "list_pipelines"
            | "search_opportunities"
            | "get_opportunity"
            | "create_opportunity"
            | "update_opportunity"
            | "list_users"
    )
}

/// What a tool does to HighLevel, for its annotations.
#[derive(Clone, Copy, PartialEq)]
enum Effect {
    Read,
    Create,
    /// Overwrites the fields it's given.
    Update,
}

fn tool(name: &str, title: &str, description: &str, effect: Effect, input: Value) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": input,
        "annotations": {
            "title": title,
            "readOnlyHint": effect == Effect::Read,
            "destructiveHint": effect == Effect::Update,
            "idempotentHint": effect != Effect::Create,
            "openWorldHint": true,
        },
    })
}

fn string(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

fn location() -> Value {
    string(
        "Sub-account (location) ID. Required when the connection is an agency's (see list_locations); a sub-account's own connection may omit it.",
    )
}

fn limit() -> Value {
    json!({"type": "integer", "minimum": 1, "maximum": 100, "description": "Results per page (default 20)."})
}

fn page() -> Value {
    json!({"type": "integer", "minimum": 1, "description": "Page number (default 1)."})
}

fn one_of(values: &[&str]) -> Value {
    json!({"type": "string", "enum": values})
}

fn time(description: &str) -> Value {
    json!({"type": ["string", "integer"], "description": description})
}

/// A tool's input schema: an object with these properties, `location_id`
/// among them unless `scoped` is false.
fn input(required: &[&str], scoped: bool, properties: Value) -> Value {
    let mut properties = properties;
    if scoped {
        properties["location_id"] = location();
    }
    json!({"type": "object", "required": required, "properties": properties})
}

fn contact_fields() -> Value {
    json!({
        "first_name": string("First name."),
        "last_name": string("Last name."),
        "email": string("Email address."),
        "phone": string("Phone number, E.164 preferred (a plus, the country code, then the number)."),
        "company_name": string("Company name."),
        "tags": {"type": "array", "items": {"type": "string"}, "description": "Tags; on update, these replace the contact's tags."},
    })
}

pub fn tools() -> Vec<Value> {
    let mut update_contact = contact_fields();
    update_contact["contact_id"] = string("Contact ID.");
    let opportunity_fields = |required: bool| {
        let mut fields = json!({
            "name": string("Opportunity name."),
            "pipeline_id": string("Pipeline ID (see list_pipelines)."),
            "pipeline_stage_id": string("Stage ID within the pipeline."),
            "status": one_of(OPPORTUNITY_STATUSES),
            "monetary_value": {"type": "number", "description": "Value in the sub-account's currency."},
            "assigned_to": string("User ID of the owner (see list_users)."),
        });
        if required {
            fields["contact_id"] = string("Contact ID.");
        } else {
            fields["opportunity_id"] = string("Opportunity ID.");
        }
        fields
    };
    vec![
        tool(
            "list_locations",
            "List sub-accounts",
            "List the sub-accounts (locations) this connection reaches: an agency's connection lists every sub-account the app is installed on, a sub-account's lists itself. Other tools take their IDs as location_id.",
            Effect::Read,
            input(&[], false, json!({})),
        ),
        tool(
            "search_contacts",
            "Search contacts",
            "Search a sub-account's contacts by name, email, phone, or company.",
            Effect::Read,
            input(
                &[],
                true,
                json!({"query": string("Search text."), "limit": limit(), "page": page()}),
            ),
        ),
        tool(
            "get_contact",
            "Get contact",
            "Get a contact by ID.",
            Effect::Read,
            input(
                &["contact_id"],
                true,
                json!({"contact_id": string("Contact ID.")}),
            ),
        ),
        tool(
            "create_contact",
            "Create contact",
            "Create a contact in a sub-account. Give at least one of email, phone, first_name, or last_name.",
            Effect::Create,
            input(&[], true, contact_fields()),
        ),
        tool(
            "update_contact",
            "Update contact",
            "Update a contact's fields; only those given change.",
            Effect::Update,
            input(&["contact_id"], true, update_contact),
        ),
        tool(
            "search_conversations",
            "Search conversations",
            "Search a sub-account's conversations, newest first, by text or contact.",
            Effect::Read,
            input(
                &[],
                true,
                json!({"query": string("Search text."), "contact_id": string("Only this contact's conversations."), "limit": limit()}),
            ),
        ),
        tool(
            "list_messages",
            "List messages",
            "List a conversation's messages, newest first. Page back with last_message_id.",
            Effect::Read,
            input(
                &["conversation_id"],
                true,
                json!({
                    "conversation_id": string("Conversation ID."),
                    "limit": limit(),
                    "last_message_id": string("The last message ID of the previous page."),
                }),
            ),
        ),
        tool(
            "send_message",
            "Send message",
            "Send a message to a contact over SMS, email, or another channel; it goes out from the sub-account.",
            Effect::Create,
            input(
                &["contact_id", "type", "message"],
                true,
                json!({
                    "contact_id": string("Contact ID."),
                    "type": one_of(MESSAGE_TYPES),
                    "message": string("Message text."),
                    "subject": string("Email subject."),
                    "html": string("Email body as HTML."),
                }),
            ),
        ),
        tool(
            "list_calendars",
            "List calendars",
            "List a sub-account's calendars.",
            Effect::Read,
            input(&[], true, json!({})),
        ),
        tool(
            "list_calendar_events",
            "List calendar events",
            "List appointments between start_time and end_time for one calendar, user, or calendar group (give one of the three).",
            Effect::Read,
            input(
                &["start_time", "end_time"],
                true,
                json!({
                    "calendar_id": string("Calendar ID."),
                    "user_id": string("User ID."),
                    "group_id": string("Calendar group ID."),
                    "start_time": time("ISO 8601 time or epoch milliseconds."),
                    "end_time": time("ISO 8601 time or epoch milliseconds."),
                }),
            ),
        ),
        tool(
            "create_appointment",
            "Create appointment",
            "Book an appointment for a contact on a calendar.",
            Effect::Create,
            input(
                &["calendar_id", "contact_id", "start_time"],
                true,
                json!({
                    "calendar_id": string("Calendar ID."),
                    "contact_id": string("Contact ID."),
                    "start_time": string("ISO 8601 time, for example 2026-12-05T15:00:00-05:00."),
                    "end_time": string("ISO 8601 time; the calendar's slot length when omitted."),
                    "title": string("Appointment title."),
                    "appointment_status": one_of(&["new", "confirmed"]),
                }),
            ),
        ),
        tool(
            "list_pipelines",
            "List pipelines",
            "List a sub-account's opportunity pipelines and their stages.",
            Effect::Read,
            input(&[], true, json!({})),
        ),
        tool(
            "search_opportunities",
            "Search opportunities",
            "Search a sub-account's opportunities by text, pipeline, stage, status, or contact.",
            Effect::Read,
            input(
                &[],
                true,
                json!({
                    "query": string("Search text."),
                    "pipeline_id": string("Pipeline ID."),
                    "pipeline_stage_id": string("Stage ID."),
                    "status": one_of(&["open", "won", "lost", "abandoned", "all"]),
                    "contact_id": string("Contact ID."),
                    "limit": limit(),
                    "page": page(),
                }),
            ),
        ),
        tool(
            "get_opportunity",
            "Get opportunity",
            "Get an opportunity by ID.",
            Effect::Read,
            input(
                &["opportunity_id"],
                true,
                json!({"opportunity_id": string("Opportunity ID.")}),
            ),
        ),
        tool(
            "create_opportunity",
            "Create opportunity",
            "Create an opportunity for a contact in a pipeline; status is open unless given.",
            Effect::Create,
            input(
                &["pipeline_id", "name", "contact_id"],
                true,
                opportunity_fields(true),
            ),
        ),
        tool(
            "update_opportunity",
            "Update opportunity",
            "Update an opportunity's fields; only those given change.",
            Effect::Update,
            input(&["opportunity_id"], true, opportunity_fields(false)),
        ),
        tool(
            "list_users",
            "List users",
            "List a sub-account's users, for assigned_to and user_id.",
            Effect::Read,
            input(&[], true, json!({})),
        ),
    ]
}

#[derive(Default, Deserialize)]
struct Args {
    location_id: Option<String>,
    query: Option<String>,
    limit: Option<u32>,
    page: Option<u32>,
    contact_id: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    company_name: Option<String>,
    tags: Option<Vec<String>>,
    conversation_id: Option<String>,
    last_message_id: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    message: Option<String>,
    subject: Option<String>,
    html: Option<String>,
    calendar_id: Option<String>,
    user_id: Option<String>,
    group_id: Option<String>,
    start_time: Option<Value>,
    end_time: Option<Value>,
    title: Option<String>,
    appointment_status: Option<String>,
    pipeline_id: Option<String>,
    pipeline_stage_id: Option<String>,
    status: Option<String>,
    opportunity_id: Option<String>,
    name: Option<String>,
    monetary_value: Option<f64>,
    assigned_to: Option<String>,
}

fn arguments(value: &Value) -> Result<Args, ToolError> {
    let value = if value.is_null() { &json!({}) } else { value };
    serde_json::from_value(value.clone())
        .map_err(|error| ToolError::Failed(format!("Invalid arguments: {error}")))
}

fn failed(message: impl Into<String>) -> ToolError {
    ToolError::Failed(message.into())
}

/// One call's parameters under HighLevel's names, checked before anything
/// reaches HighLevel: a read's query string or a write's JSON body. Errors
/// name the tool's own argument.
#[derive(Default)]
struct Fields(Vec<(&'static str, Value)>);

impl Fields {
    fn with(mut self, key: &'static str, value: impl Into<Value>) -> Self {
        self.0.push((key, value.into()));
        self
    }

    fn required(
        self,
        key: &'static str,
        argument: &str,
        value: Option<&String>,
    ) -> Result<Self, ToolError> {
        match value.map(|value| value.trim()) {
            Some(value) if !value.is_empty() => Ok(self.with(key, value)),
            _ => Err(failed(format!("{argument} is required"))),
        }
    }

    fn optional(self, key: &'static str, value: Option<&String>) -> Self {
        match value.map(|value| value.trim()) {
            Some(value) if !value.is_empty() => self.with(key, value),
            _ => self,
        }
    }

    fn number(
        self,
        key: &'static str,
        argument: &str,
        value: Option<u32>,
        max: u32,
        default: Option<u32>,
    ) -> Result<Self, ToolError> {
        match value.or(default) {
            Some(value) if !(1..=max).contains(&value) => {
                Err(failed(format!("{argument} must be between 1 and {max}")))
            }
            Some(value) => Ok(self.with(key, value)),
            None => Ok(self),
        }
    }

    fn limit(self, key: &'static str, value: Option<u32>) -> Result<Self, ToolError> {
        self.number(key, "limit", value, 100, Some(20))
    }

    fn page(self, key: &'static str, value: Option<u32>) -> Result<Self, ToolError> {
        self.number(key, "page", value, 10_000, None)
    }

    fn one_of(
        self,
        key: &'static str,
        argument: &str,
        value: Option<&String>,
        allowed: &[&str],
    ) -> Result<Self, ToolError> {
        match value {
            Some(value) if !allowed.contains(&value.as_str()) => Err(failed(format!(
                "{argument} must be one of {}",
                allowed.join(", ")
            ))),
            _ => Ok(self.optional(key, value)),
        }
    }

    fn has_any(&self, keys: &[&str]) -> bool {
        self.0.iter().any(|(key, _)| keys.contains(key))
    }

    fn query(self) -> Vec<(&'static str, String)> {
        self.0
            .into_iter()
            .map(|(key, value)| match value {
                Value::String(text) => (key, text),
                other => (key, other.to_string()),
            })
            .collect()
    }

    fn body(self) -> Value {
        Value::Object(
            self.0
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect::<Map<_, _>>(),
        )
    }
}

/// A contact's fields under HighLevel's names.
fn contact(fields: Fields, a: &Args) -> Fields {
    let fields = fields
        .optional("firstName", a.first_name.as_ref())
        .optional("lastName", a.last_name.as_ref())
        .optional("email", a.email.as_ref())
        .optional("phone", a.phone.as_ref())
        .optional("companyName", a.company_name.as_ref());
    match &a.tags {
        Some(tags) => fields.with("tags", tags.clone()),
        None => fields,
    }
}

/// An opportunity's optional fields under HighLevel's names.
fn opportunity(fields: Fields, a: &Args) -> Fields {
    let fields = fields
        .optional("pipelineStageId", a.pipeline_stage_id.as_ref())
        .optional("assignedTo", a.assigned_to.as_ref());
    match a.monetary_value {
        Some(value) => fields.with("monetaryValue", value),
        None => fields,
    }
}

/// An ISO 8601 time or epoch milliseconds, as epoch milliseconds.
fn epoch_ms(argument: &str, value: Option<&Value>) -> Result<i64, ToolError> {
    let invalid = || {
        failed(format!(
            "{argument} must be an ISO 8601 time or epoch milliseconds"
        ))
    };
    match value {
        None | Some(Value::Null) => Err(failed(format!("{argument} is required"))),
        Some(Value::Number(number)) => number.as_i64().ok_or_else(invalid),
        Some(Value::String(text)) => {
            let text = text.trim();
            text.parse::<i64>().or_else(|_| {
                DateTime::parse_from_rfc3339(text)
                    .map(|time| time.timestamp_millis())
                    .map_err(|_| invalid())
            })
        }
        Some(_) => Err(invalid()),
    }
}

/// One request to HighLevel: a read sends `fields` as its query, a write as
/// its JSON body.
struct Request {
    method: Method,
    path: Vec<String>,
    fields: Fields,
}

impl Request {
    fn get(path: &[&str], fields: Fields) -> Self {
        Self::new(Method::GET, path, fields)
    }

    fn new(method: Method, path: &[&str], fields: Fields) -> Self {
        Self {
            method,
            path: path.iter().map(|segment| (*segment).to_owned()).collect(),
            fields,
        }
    }
}

/// An id that goes into the path, checked like any required argument.
fn id(argument: &str, value: Option<&String>) -> Result<String, ToolError> {
    match value.map(|value| value.trim()) {
        Some(value) if !value.is_empty() => Ok(value.to_owned()),
        _ => Err(failed(format!("{argument} is required"))),
    }
}

/// The request tool `name` makes with `a` for sub-account `location_id`, or
/// why it makes none. Every tool but `list_locations`.
fn plan(name: &str, a: &Args, location_id: &str) -> Result<Request, ToolError> {
    let at = || Fields::default().with("locationId", location_id);
    Ok(match name {
        "search_contacts" => Request::new(
            Method::POST,
            &["contacts", "search"],
            at().limit("pageLimit", a.limit)?
                .page("page", a.page)?
                .optional("query", a.query.as_ref()),
        ),
        "get_contact" => Request::get(
            &["contacts", &id("contact_id", a.contact_id.as_ref())?],
            Fields::default(),
        ),
        "create_contact" => {
            let fields = contact(at(), a);
            if !fields.has_any(&["email", "phone", "firstName", "lastName"]) {
                return Err(failed(
                    "one of email, phone, first_name, or last_name is required",
                ));
            }
            Request::new(Method::POST, &["contacts", ""], fields)
        }
        "update_contact" => {
            let contact_id = id("contact_id", a.contact_id.as_ref())?;
            let fields = contact(Fields::default(), a);
            if fields.0.is_empty() {
                return Err(failed("give at least one field to change"));
            }
            Request::new(Method::PUT, &["contacts", &contact_id], fields)
        }
        "search_conversations" => Request::get(
            &["conversations", "search"],
            at().optional("query", a.query.as_ref())
                .optional("contactId", a.contact_id.as_ref())
                .limit("limit", a.limit)?,
        ),
        "list_messages" => Request::get(
            &[
                "conversations",
                &id("conversation_id", a.conversation_id.as_ref())?,
                "messages",
            ],
            Fields::default()
                .limit("limit", a.limit)?
                .optional("lastMessageId", a.last_message_id.as_ref()),
        ),
        "send_message" => Request::new(
            Method::POST,
            &["conversations", "messages"],
            Fields::default()
                .one_of(
                    "type",
                    "type",
                    Some(&id("type", a.kind.as_ref())?),
                    MESSAGE_TYPES,
                )?
                .required("contactId", "contact_id", a.contact_id.as_ref())?
                .required("message", "message", a.message.as_ref())?
                .optional("subject", a.subject.as_ref())
                .optional("html", a.html.as_ref()),
        ),
        "list_calendars" => Request::get(&["calendars", ""], at()),
        "list_calendar_events" => {
            let fields = at()
                .optional("calendarId", a.calendar_id.as_ref())
                .optional("userId", a.user_id.as_ref())
                .optional("groupId", a.group_id.as_ref());
            if !fields.has_any(&["calendarId", "userId", "groupId"]) {
                return Err(failed(
                    "one of calendar_id, user_id, or group_id is required",
                ));
            }
            Request::get(
                &["calendars", "events"],
                fields
                    .with("startTime", epoch_ms("start_time", a.start_time.as_ref())?)
                    .with("endTime", epoch_ms("end_time", a.end_time.as_ref())?),
            )
        }
        "create_appointment" => {
            let text =
                |value: &Option<Value>| value.as_ref().and_then(Value::as_str).map(str::to_owned);
            Request::new(
                Method::POST,
                &["calendars", "events", "appointments"],
                Fields::default()
                    .required("calendarId", "calendar_id", a.calendar_id.as_ref())?
                    .with("locationId", location_id)
                    .required("contactId", "contact_id", a.contact_id.as_ref())?
                    .required("startTime", "start_time", text(&a.start_time).as_ref())?
                    .optional("endTime", text(&a.end_time).as_ref())
                    .optional("title", a.title.as_ref())
                    .one_of(
                        "appointmentStatus",
                        "appointment_status",
                        a.appointment_status.as_ref(),
                        &["new", "confirmed"],
                    )?,
            )
        }
        "list_pipelines" => Request::get(&["opportunities", "pipelines"], at()),
        "search_opportunities" => Request::get(
            &["opportunities", "search"],
            Fields::default()
                .with("location_id", location_id)
                .optional("q", a.query.as_ref())
                .optional("pipeline_id", a.pipeline_id.as_ref())
                .optional("pipeline_stage_id", a.pipeline_stage_id.as_ref())
                .one_of(
                    "status",
                    "status",
                    a.status.as_ref(),
                    &["open", "won", "lost", "abandoned", "all"],
                )?
                .optional("contact_id", a.contact_id.as_ref())
                .limit("limit", a.limit)?
                .page("page", a.page)?,
        ),
        "get_opportunity" => Request::get(
            &[
                "opportunities",
                &id("opportunity_id", a.opportunity_id.as_ref())?,
            ],
            Fields::default(),
        ),
        "create_opportunity" => Request::new(
            Method::POST,
            &["opportunities", ""],
            opportunity(
                at().required("pipelineId", "pipeline_id", a.pipeline_id.as_ref())?
                    .required("name", "name", a.name.as_ref())?
                    .required("contactId", "contact_id", a.contact_id.as_ref())?
                    .one_of(
                        "status",
                        "status",
                        Some(&a.status.clone().unwrap_or_else(|| "open".to_owned())),
                        OPPORTUNITY_STATUSES,
                    )?,
                a,
            ),
        ),
        "update_opportunity" => {
            let opportunity_id = id("opportunity_id", a.opportunity_id.as_ref())?;
            let fields = opportunity(
                Fields::default()
                    .optional("name", a.name.as_ref())
                    .optional("pipelineId", a.pipeline_id.as_ref())
                    .one_of("status", "status", a.status.as_ref(), OPPORTUNITY_STATUSES)?,
                a,
            );
            if fields.0.is_empty() {
                return Err(failed("give at least one field to change"));
            }
            Request::new(Method::PUT, &["opportunities", &opportunity_id], fields)
        }
        "list_users" => Request::get(&["users", ""], at()),
        _ => return Err(failed("Unknown tool")),
    })
}

/// A sub-account's own location, as `list_locations` lists it.
fn own_location(body: &Value) -> Value {
    let location = &body["location"];
    json!({"locations": [{
        "id": location["id"],
        "name": location["name"],
        "timezone": location["timezone"],
    }]})
}

/// The sub-accounts an agency installed the app on, as `list_locations` lists
/// them.
fn installed_locations(body: &Value) -> Value {
    let locations: Vec<Value> = body["locations"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|location| {
            json!({
                "id": location["_id"],
                "name": location["name"],
                "address": location["address"],
            })
        })
        .collect();
    json!({"locations": locations})
}

/// HighLevel refusing to mint a Location token: unless the token itself is no
/// good, the app isn't installed on that sub-account.
fn mint_failure(error: DriveError, location_id: &str) -> ToolError {
    match error {
        DriveError::Api {
            status: 400 | 403 | 404,
            ..
        } => failed(format!(
            "Sub-account {location_id} hasn't authorized this connection; call list_locations"
        )),
        other => other.into(),
    }
}

pub async fn call(
    api: &HighLevelApi,
    token: &str,
    name: &str,
    arguments_value: &Value,
) -> Result<Value, ToolError> {
    if !has_tool(name) {
        return Err(failed("Unknown tool"));
    }
    let a = arguments(arguments_value)?;
    let class = token_class(token).map_err(|_| failed(UNREADABLE_TOKEN))?;
    if name == "list_locations" {
        return Ok(match &class {
            TokenClass::Location { location_id } => {
                own_location(&api.get(token, &["locations", location_id], &[]).await?)
            }
            TokenClass::Company { company_id, app_id } => installed_locations(
                &api.get(
                    token,
                    &["oauth", "installedLocations"],
                    &[
                        ("companyId", company_id.clone()),
                        ("appId", app_id.clone()),
                        ("isInstalled", "true".to_owned()),
                    ],
                )
                .await?,
            ),
        });
    }
    let resolved = resolve_location(&class, a.location_id.as_deref()).map_err(failed)?;
    let request = plan(name, &a, resolved.location_id())?;
    let token = match (&resolved, &class) {
        (Resolved::MintFor(location_id), TokenClass::Company { company_id, .. }) => api
            .location_token(token, company_id, location_id)
            .await
            .map_err(|error| mint_failure(error, location_id))?,
        _ => token.to_owned(),
    };
    let path: Vec<&str> = request.path.iter().map(String::as_str).collect();
    Ok(if request.method == Method::GET {
        api.get(&token, &path, &request.fields.query()).await?
    } else {
        api.send(request.method, &token, &path, &request.fields.body())
            .await?
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use serde_json::{Value, json};
    use url::Url;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{body_json, body_string_contains, header, method, path, query_param},
    };

    use super::{
        Args, DriveError, HighLevelApi, ToolError, call, epoch_ms, has_tool, installed_locations,
        mint_failure, own_location, plan, tools,
    };

    /// A token shaped like HighLevel's, with `claims` as its payload.
    fn jwt(claims: Value) -> String {
        format!(
            "eyJhbGciOiJSUzI1NiJ9.{}.c2lnbmF0dXJl",
            URL_SAFE_NO_PAD.encode(claims.to_string())
        )
    }

    fn location_token() -> String {
        jwt(
            json!({"authClass": "Location", "authClassId": "loc1", "oauthMeta": {"client": "app1"}}),
        )
    }

    fn company_token() -> String {
        jwt(json!({"authClass": "Company", "authClassId": "co1", "oauthMeta": {"client": "app1"}}))
    }

    fn api(server: &MockServer) -> HighLevelApi {
        HighLevelApi::with_base_url(Url::parse(&server.uri()).unwrap()).unwrap()
    }

    async fn run(
        server: &MockServer,
        token: &str,
        name: &str,
        args: Value,
    ) -> Result<Value, ToolError> {
        call(&api(server), token, name, &args).await
    }

    fn failed(result: Result<Value, ToolError>) -> String {
        match result {
            Err(ToolError::Failed(message)) => message,
            Err(ToolError::Unauthorized) => panic!("unauthorized"),
            Ok(value) => panic!("succeeded: {value}"),
        }
    }

    fn args(value: Value) -> Args {
        serde_json::from_value(value).unwrap()
    }

    fn plan_failure(name: &str, value: Value) -> String {
        match plan(name, &args(value), "loc1") {
            Err(ToolError::Failed(message)) => message,
            _ => panic!("{name} planned a request"),
        }
    }

    #[test]
    fn tool_names_are_unique_and_only_writes_say_so() {
        let definitions = tools();
        let names: HashSet<_> = definitions
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(definitions.len(), 17);
        assert_eq!(names.len(), definitions.len());
        let writes: Vec<_> = definitions
            .iter()
            .filter(|tool| tool["annotations"]["readOnlyHint"] == false)
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            writes,
            [
                "create_contact",
                "update_contact",
                "send_message",
                "create_appointment",
                "create_opportunity",
                "update_opportunity"
            ]
        );
        for tool in &definitions {
            let name = tool["name"].as_str().unwrap();
            assert!(has_tool(name));
            assert_eq!(
                tool["inputSchema"]["properties"]["location_id"].is_object(),
                name != "list_locations",
                "{name}"
            );
        }
        assert!(!has_tool("delete_contact"));
    }

    #[test]
    fn times_are_sent_as_epoch_milliseconds() {
        assert_eq!(
            epoch_ms("start_time", Some(&json!("2026-12-05T00:00:00Z"))).ok(),
            Some(1_796_428_800_000)
        );
        assert_eq!(
            epoch_ms("start_time", Some(&json!("2026-12-05T00:00:00-05:00"))).ok(),
            Some(1_796_446_800_000)
        );
        assert_eq!(epoch_ms("start_time", Some(&json!(17))).ok(), Some(17));
        assert_eq!(epoch_ms("start_time", Some(&json!("17"))).ok(), Some(17));
        for value in [json!("tomorrow"), json!(1.5), json!(true)] {
            assert!(epoch_ms("start_time", Some(&value)).is_err(), "{value}");
        }
        assert!(epoch_ms("start_time", None).is_err());
    }

    #[test]
    fn bad_input_is_refused_in_the_tools_own_words() {
        for (name, value, message) in [
            (
                "get_contact",
                json!({"contact_id": " "}),
                "contact_id is required",
            ),
            (
                "create_contact",
                json!({"company_name": "Acme"}),
                "one of email, phone, first_name, or last_name is required",
            ),
            (
                "update_contact",
                json!({"contact_id": "c1"}),
                "give at least one field to change",
            ),
            (
                "search_contacts",
                json!({"limit": 101}),
                "limit must be between 1 and 100",
            ),
            (
                "search_contacts",
                json!({"page": 0}),
                "page must be between 1 and 10000",
            ),
            (
                "send_message",
                json!({"contact_id": "c1", "message": "hi"}),
                "type is required",
            ),
            (
                "send_message",
                json!({"contact_id": "c1", "type": "Fax", "message": "hi"}),
                "type must be one of SMS, Email, WhatsApp, IG, FB, Custom, Live_Chat",
            ),
            (
                "list_calendar_events",
                json!({"start_time": 1, "end_time": 2}),
                "one of calendar_id, user_id, or group_id is required",
            ),
            (
                "list_calendar_events",
                json!({"calendar_id": "cal1", "start_time": 1}),
                "end_time is required",
            ),
            (
                "create_appointment",
                json!({"calendar_id": "cal1", "contact_id": "c1", "start_time": "2026-12-05T15:00:00Z", "appointment_status": "maybe"}),
                "appointment_status must be one of new, confirmed",
            ),
            (
                "search_opportunities",
                json!({"status": "closed"}),
                "status must be one of open, won, lost, abandoned, all",
            ),
            (
                "create_opportunity",
                json!({"pipeline_id": "p1", "name": "Deal"}),
                "contact_id is required",
            ),
            (
                "create_opportunity",
                json!({"pipeline_id": "p1", "name": "Deal", "contact_id": "c1", "status": "all"}),
                "status must be one of open, won, lost, abandoned",
            ),
            (
                "update_opportunity",
                json!({"opportunity_id": "o1"}),
                "give at least one field to change",
            ),
        ] {
            assert_eq!(plan_failure(name, value), message, "{name}");
        }
    }

    #[test]
    fn list_locations_trims_highlevels_answer() {
        assert_eq!(
            own_location(
                &json!({"location": {"id": "loc1", "name": "Shop", "timezone": "US/Eastern", "email": "x"}})
            ),
            json!({"locations": [{"id": "loc1", "name": "Shop", "timezone": "US/Eastern"}]})
        );
        assert_eq!(
            installed_locations(&json!({"locations": [
                {"_id": "loc1", "name": "Shop", "address": "1 Example Plaza", "isInstalled": true},
                {"_id": "loc2", "name": "Cafe", "address": null},
            ], "count": 2})),
            json!({"locations": [
                {"id": "loc1", "name": "Shop", "address": "1 Example Plaza"},
                {"id": "loc2", "name": "Cafe", "address": null},
            ]})
        );
        assert_eq!(installed_locations(&json!({})), json!({"locations": []}));
    }

    #[test]
    fn a_refused_mint_means_the_sub_account_never_authorized() {
        for status in [400, 403, 404] {
            let error = DriveError::Api {
                service: "HighLevel API",
                status,
                message: "no".into(),
            };
            assert_eq!(
                failed(Err(mint_failure(error, "loc2"))),
                "Sub-account loc2 hasn't authorized this connection; call list_locations"
            );
        }
        assert!(matches!(
            mint_failure(DriveError::Unauthorized, "loc2"),
            ToolError::Unauthorized
        ));
    }

    /// `name` with `args`, on a Location token for loc1, makes exactly this
    /// request and returns HighLevel's answer as it came.
    async fn check(
        name: &str,
        args: Value,
        verb: &str,
        route: &str,
        query: &[(&str, &str)],
        body: Option<Value>,
    ) {
        let server = MockServer::start().await;
        let version = if route.starts_with("/conversations") {
            "2021-04-15"
        } else {
            "2021-07-28"
        };
        let mut mock = Mock::given(method(verb))
            .and(path(route))
            .and(header(
                "authorization",
                format!("Bearer {}", location_token()),
            ))
            .and(header("accept", "application/json"))
            .and(header("version", version));
        for (key, value) in query {
            mock = mock.and(query_param(*key, *value));
        }
        if let Some(body) = body {
            mock = mock.and(body_json(body));
        }
        mock.respond_with(ResponseTemplate::new(200).set_body_json(json!({"answer": name})))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            run(&server, &location_token(), name, args)
                .await
                .unwrap_or_else(|_| panic!("{name} failed")),
            json!({"answer": name})
        );
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1, "{name}");
        assert_eq!(
            requests[0].url.query_pairs().count(),
            query.len(),
            "{name} sent {:?}",
            requests[0].url.query()
        );
        server.verify().await;
    }

    #[tokio::test]
    async fn contact_tools_make_highlevels_requests() {
        check(
            "search_contacts",
            json!({"query": "ada", "page": 2}),
            "POST",
            "/contacts/search",
            &[],
            Some(json!({"locationId": "loc1", "pageLimit": 20, "page": 2, "query": "ada"})),
        )
        .await;
        check(
            "get_contact",
            json!({"contact_id": "c1"}),
            "GET",
            "/contacts/c1",
            &[],
            None,
        )
        .await;
        check(
            "create_contact",
            json!({"first_name": "Ada", "email": "ada@example.com", "company_name": "Acme", "tags": ["vip"], "location_id": "loc1"}),
            "POST",
            "/contacts/",
            &[],
            Some(json!({
                "locationId": "loc1", "firstName": "Ada", "email": "ada@example.com",
                "companyName": "Acme", "tags": ["vip"],
            })),
        )
        .await;
        check(
            "update_contact",
            json!({"contact_id": "c1", "last_name": "Lovelace", "phone": "555-0100"}),
            "PUT",
            "/contacts/c1",
            &[],
            Some(json!({"lastName": "Lovelace", "phone": "555-0100"})),
        )
        .await;
    }

    #[tokio::test]
    async fn conversation_tools_make_highlevels_requests() {
        check(
            "search_conversations",
            json!({"contact_id": "c1", "limit": 5}),
            "GET",
            "/conversations/search",
            &[("locationId", "loc1"), ("contactId", "c1"), ("limit", "5")],
            None,
        )
        .await;
        check(
            "list_messages",
            json!({"conversation_id": "conv1", "last_message_id": "m9"}),
            "GET",
            "/conversations/conv1/messages",
            &[("limit", "20"), ("lastMessageId", "m9")],
            None,
        )
        .await;
        check(
            "send_message",
            json!({"contact_id": "c1", "type": "Email", "message": "hi", "subject": "Hello", "html": "<p>hi</p>"}),
            "POST",
            "/conversations/messages",
            &[],
            Some(json!({
                "type": "Email", "contactId": "c1", "message": "hi",
                "subject": "Hello", "html": "<p>hi</p>",
            })),
        )
        .await;
    }

    #[tokio::test]
    async fn calendar_tools_make_highlevels_requests() {
        check(
            "list_calendars",
            json!({}),
            "GET",
            "/calendars/",
            &[("locationId", "loc1")],
            None,
        )
        .await;
        check(
            "list_calendar_events",
            json!({"calendar_id": "cal1", "start_time": "2026-12-05T00:00:00Z", "end_time": 1_796_515_200_000_i64}),
            "GET",
            "/calendars/events",
            &[
                ("locationId", "loc1"),
                ("calendarId", "cal1"),
                ("startTime", "1796428800000"),
                ("endTime", "1796515200000"),
            ],
            None,
        )
        .await;
        check(
            "create_appointment",
            json!({"calendar_id": "cal1", "contact_id": "c1", "start_time": "2026-12-05T15:00:00Z", "title": "Intro", "appointment_status": "confirmed"}),
            "POST",
            "/calendars/events/appointments",
            &[],
            Some(json!({
                "calendarId": "cal1", "locationId": "loc1", "contactId": "c1",
                "startTime": "2026-12-05T15:00:00Z", "title": "Intro", "appointmentStatus": "confirmed",
            })),
        )
        .await;
    }

    #[tokio::test]
    async fn opportunity_and_user_tools_make_highlevels_requests() {
        check(
            "list_pipelines",
            json!({}),
            "GET",
            "/opportunities/pipelines",
            &[("locationId", "loc1")],
            None,
        )
        .await;
        check(
            "search_opportunities",
            json!({"query": "deal", "pipeline_id": "p1", "status": "open", "contact_id": "c1", "page": 3}),
            "GET",
            "/opportunities/search",
            &[
                ("location_id", "loc1"),
                ("q", "deal"),
                ("pipeline_id", "p1"),
                ("status", "open"),
                ("contact_id", "c1"),
                ("limit", "20"),
                ("page", "3"),
            ],
            None,
        )
        .await;
        check(
            "get_opportunity",
            json!({"opportunity_id": "o1"}),
            "GET",
            "/opportunities/o1",
            &[],
            None,
        )
        .await;
        check(
            "create_opportunity",
            json!({"pipeline_id": "p1", "name": "Deal", "contact_id": "c1", "monetary_value": 1200.5, "assigned_to": "u1"}),
            "POST",
            "/opportunities/",
            &[],
            Some(json!({
                "locationId": "loc1", "pipelineId": "p1", "name": "Deal", "contactId": "c1",
                "status": "open", "monetaryValue": 1200.5, "assignedTo": "u1",
            })),
        )
        .await;
        check(
            "update_opportunity",
            json!({"opportunity_id": "o1", "status": "won", "pipeline_stage_id": "s2"}),
            "PUT",
            "/opportunities/o1",
            &[],
            Some(json!({"status": "won", "pipelineStageId": "s2"})),
        )
        .await;
        check(
            "list_users",
            json!({}),
            "GET",
            "/users/",
            &[("locationId", "loc1")],
            None,
        )
        .await;
    }

    #[tokio::test]
    async fn list_locations_lists_what_the_token_reaches() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/locations/loc1"))
            .and(header(
                "authorization",
                format!("Bearer {}", location_token()),
            ))
            .and(header("version", "2021-07-28"))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                json!({"location": {"id": "loc1", "name": "Shop", "timezone": "UTC"}}),
            ))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/oauth/installedLocations"))
            .and(header(
                "authorization",
                format!("Bearer {}", company_token()),
            ))
            .and(query_param("companyId", "co1"))
            .and(query_param("appId", "app1"))
            .and(query_param("isInstalled", "true"))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                json!({"locations": [{"_id": "loc2", "name": "Cafe", "address": "2 Example Plaza"}]}),
            ))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            run(&server, &location_token(), "list_locations", json!({}))
                .await
                .ok(),
            Some(json!({"locations": [{"id": "loc1", "name": "Shop", "timezone": "UTC"}]}))
        );
        assert_eq!(
            run(&server, &company_token(), "list_locations", Value::Null)
                .await
                .ok(),
            Some(
                json!({"locations": [{"id": "loc2", "name": "Cafe", "address": "2 Example Plaza"}]})
            )
        );
        server.verify().await;
    }

    #[tokio::test]
    async fn a_company_token_mints_once_and_reuses_the_minted_token() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/oauth/locationToken"))
            .and(header("authorization", format!("Bearer {}", company_token())))
            .and(header("version", "2021-07-28"))
            .and(body_string_contains("companyId=co1"))
            .and(body_string_contains("locationId=loc2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                json!({"access_token": "minted", "token_type": "Bearer", "expires_in": 86399, "locationId": "loc2"}),
            ))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/calendars/"))
            .and(header("authorization", "Bearer minted"))
            .and(query_param("locationId", "loc2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"calendars": []})))
            .expect(2)
            .mount(&server)
            .await;
        let api = api(&server);
        for _ in 0..2 {
            assert_eq!(
                call(
                    &api,
                    &company_token(),
                    "list_calendars",
                    &json!({"location_id": "loc2"})
                )
                .await
                .ok(),
                Some(json!({"calendars": []}))
            );
        }
        server.verify().await;
    }

    #[tokio::test]
    async fn a_mint_highlevel_refuses_or_rejects_says_why() {
        let server = MockServer::start().await;
        Mock::given(path("/oauth/locationToken"))
            .and(body_string_contains("locationId=loc2"))
            .respond_with(
                ResponseTemplate::new(403)
                    .set_body_json(json!({"statusCode": 403, "message": "Forbidden resource"})),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(path("/oauth/locationToken"))
            .and(body_string_contains("locationId=loc3"))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_json(json!({"statusCode": 401, "message": "Invalid JWT"})),
            )
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            failed(
                run(
                    &server,
                    &company_token(),
                    "list_users",
                    json!({"location_id": "loc2"})
                )
                .await
            ),
            "Sub-account loc2 hasn't authorized this connection; call list_locations"
        );
        assert!(matches!(
            run(
                &server,
                &company_token(),
                "list_users",
                json!({"location_id": "loc3"})
            )
            .await,
            Err(ToolError::Unauthorized)
        ));
        server.verify().await;
    }

    #[tokio::test]
    async fn highlevels_refusals_read_plainly_and_dead_tokens_ask_for_a_refresh() {
        let server = MockServer::start().await;
        Mock::given(path("/contacts/expired"))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_json(json!({"statusCode": 401, "message": "Invalid JWT"})),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(path("/contacts/scoped"))
            .respond_with(ResponseTemplate::new(401).set_body_json(json!({
                "statusCode": 401,
                "message": "This authClass type is not allowed to access this scope. Please reach out to the Platform team to get it added.",
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(path("/contacts/limited"))
            .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "10"))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(path("/contacts/missing"))
            .respond_with(
                ResponseTemplate::new(400)
                    .set_body_json(json!({"statusCode": 400, "message": "Contact not found"})),
            )
            .expect(1)
            .mount(&server)
            .await;
        let get = |id: &str| json!({"contact_id": id});
        assert!(matches!(
            run(&server, &location_token(), "get_contact", get("expired")).await,
            Err(ToolError::Unauthorized)
        ));
        let scope = failed(run(&server, &location_token(), "get_contact", get("scoped")).await);
        assert!(
            scope.starts_with("HighLevel API returned 401: This authClass type"),
            "{scope}"
        );
        assert!(
            scope.ends_with("(reconnect HighLevel to grant it)"),
            "{scope}"
        );
        assert_eq!(
            failed(run(&server, &location_token(), "get_contact", get("limited")).await),
            "HighLevel API returned 429: rate limited by HighLevel; try again in 10 seconds"
        );
        assert_eq!(
            failed(run(&server, &location_token(), "get_contact", get("missing")).await),
            "HighLevel API returned 400: Contact not found"
        );
        server.verify().await;
    }

    #[tokio::test]
    async fn a_read_highlevel_fails_is_sent_again_and_a_write_once() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"users": []})))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(503))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            run(&server, &location_token(), "list_users", json!({}))
                .await
                .ok(),
            Some(json!({"users": []}))
        );
        assert_eq!(
            failed(
                run(
                    &server,
                    &location_token(),
                    "send_message",
                    json!({"contact_id": "c1", "type": "SMS", "message": "hi"})
                )
                .await
            ),
            "HighLevel API returned 503: no message; try again"
        );
        server.verify().await;
    }

    #[tokio::test]
    async fn nothing_reaches_highlevel_until_the_call_is_good() {
        let server = MockServer::start().await;
        assert_eq!(
            failed(run(&server, "not-a-jwt", "list_locations", json!({})).await),
            "HighLevel sent a token Connect can't read; reconnect HighLevel"
        );
        assert_eq!(
            failed(run(&server, &company_token(), "list_users", json!({})).await),
            "location_id is required: this connection is an agency's; call list_locations"
        );
        assert_eq!(
            failed(
                run(
                    &server,
                    &location_token(),
                    "list_users",
                    json!({"location_id": "loc2"})
                )
                .await
            ),
            "This connection is for sub-account loc1 only"
        );
        assert_eq!(
            failed(
                run(
                    &server,
                    &company_token(),
                    "get_contact",
                    json!({"location_id": "loc2"})
                )
                .await
            ),
            "contact_id is required"
        );
        assert_eq!(
            failed(
                run(
                    &server,
                    &location_token(),
                    "search_contacts",
                    json!({"limit": 0})
                )
                .await
            ),
            "limit must be between 1 and 100"
        );
        assert!(
            failed(
                run(
                    &server,
                    &location_token(),
                    "get_contact",
                    json!({"contact_id": 7})
                )
                .await
            )
            .starts_with("Invalid arguments")
        );
        assert_eq!(
            failed(run(&server, &location_token(), "delete_contact", json!({})).await),
            "Unknown tool"
        );
        assert!(server.received_requests().await.unwrap().is_empty());
    }
}

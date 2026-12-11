//! **Attio REST stand-in (synthetic records, Attio's documented shapes) —
//! not Attio.**
//!
//! A synthetic workspace (`standin/workspace.json`: five companies, three
//! people, three deals, two members, five deal stages) that answers each
//! request from what it asks for, in the shapes Attio's OpenAPI document gives
//! each read: records queries honour `limit`, `offset`, a `created_at` sort and
//! a `created_at` comparison or equality filter, as Attio's filtering and sorting guide
//! describes them. Records can be added or deleted between requests, to test a
//! read against a workspace that changes under it. Other crates' tests answer
//! the connectors fake with [`AttioStandin::respond`]. It proves Macro's side
//! end to end, never compatibility with Attio itself.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use chrono::{DateTime, SecondsFormat, Utc};
use http::{Method, StatusCode};
use integrations_core::models::ApiResponse;
use serde_json::{Value, json};
use uuid::Uuid;

use import_attio_core::{Object, RecordId};

#[cfg(test)]
mod test;

/// What the stand-in calls itself everywhere it is seen.
pub const LABEL: &str =
    "Attio REST stand-in (synthetic records, Attio's documented shapes) — not Attio";

/// The synthetic workspace served.
const WORKSPACE: &str = include_str!("standin/workspace.json");
/// Records a query answers when it names no limit (List records: "Defaults
/// to 500").
const DEFAULT_LIMIT: usize = 500;
/// When the first generated company was created.
const GENERATED_FROM: &str = "2024-01-01T00:00:00.000000000Z";

/// The stand-in workspace, shared by its clones: a change through one is
/// seen by the next request any of them answers. Deals are turned on unless
/// set otherwise.
#[derive(Debug, Clone)]
pub struct AttioStandin {
    state: Arc<Mutex<State>>,
}

#[derive(Debug)]
struct State {
    workspace: Value,
    records: HashMap<Object, Vec<Value>>,
    deals: bool,
}

impl Default for AttioStandin {
    fn default() -> Self {
        Self::new()
    }
}

impl AttioStandin {
    /// The synthetic workspace with deals turned on.
    pub fn new() -> Self {
        let workspace: Value = match serde_json::from_str(WORKSPACE) {
            Ok(workspace) => workspace,
            Err(error) => panic!("the stand-in workspace is not JSON: {error}"),
        };
        let records = [Object::Companies, Object::People, Object::Deals]
            .into_iter()
            .map(|object| {
                let records = workspace["records"][object.slug()]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                (object, records)
            })
            .collect();
        Self {
            state: Arc::new(Mutex::new(State {
                workspace,
                records,
                deals: true,
            })),
        }
    }

    /// The workspace has not turned deals on: `GET /v2/objects` leaves them
    /// out and the deals' stage statuses are not found.
    pub fn without_deals(self) -> Self {
        self.lock().deals = false;
        self
    }

    /// Replace the companies with `count` copies of the first, the n-th
    /// ([`generated_company`](Self::generated_company)) created `step`
    /// seconds after the one before; a `step` of 0 creates them all at once.
    pub fn with_generated_companies(self, count: u32, step: i64) -> Self {
        {
            let mut state = self.lock();
            let template = state.records[&Object::Companies][0].clone();
            let companies = (0..count)
                .map(|n| company(&template, n, generated_at(i64::from(n) * step)))
                .collect();
            state.records.insert(Object::Companies, companies);
        }
        self
    }

    /// The id of the n-th generated company.
    pub fn generated_company(n: u32) -> RecordId {
        RecordId(Uuid::from_u128(
            0xc0c0_0000_0000_4000_8000_0000_0000_0000 + u128::from(n),
        ))
    }

    /// Add the n-th generated company, created `seconds` after the first.
    pub fn insert_generated_company(&self, n: u32, seconds: i64) {
        let mut state = self.lock();
        let template = state.records[&Object::Companies][0].clone();
        state
            .records
            .entry(Object::Companies)
            .or_default()
            .push(company(&template, n, generated_at(seconds)));
    }

    /// Delete a record.
    pub fn delete(&self, object: Object, id: RecordId) {
        let id = id.to_string();
        if let Some(records) = self.lock().records.get_mut(&object) {
            records.retain(|record| record["id"]["record_id"] != id.as_str());
        }
    }

    /// Answer one request as Attio would, or 404 `not_found` for a path the
    /// stand-in does not serve.
    pub fn respond(&self, method: &Method, url: &str, body: Option<&Value>) -> ApiResponse {
        let Ok(url) = url::Url::parse(url) else {
            return not_found();
        };
        let state = self.lock();
        let segments: Vec<&str> = url.path_segments().into_iter().flatten().collect();
        let objects: Vec<Object> = match state.deals {
            true => vec![Object::Companies, Object::People, Object::Deals],
            false => vec![Object::Companies, Object::People],
        };
        let object = |slug: &str| objects.iter().copied().find(|object| object.slug() == slug);
        match (method.as_str(), segments.as_slice()) {
            ("GET", ["v2", "self"]) => ok(&state.workspace["self"]),
            ("GET", ["v2", "objects"]) => {
                let listed: Vec<&Value> = state.workspace["objects"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|listed| object(listed["api_slug"].as_str().unwrap_or("")).is_some())
                    .collect();
                ok(&json!({ "data": listed }))
            }
            ("GET", ["v2", "workspace_members"]) => {
                ok(&json!({ "data": state.workspace["members"] }))
            }
            ("GET", ["v2", "objects", "deals", "attributes", "stage", "statuses"])
                if state.deals =>
            {
                ok(&json!({ "data": state.workspace["stages"] }))
            }
            ("GET", ["v2", "objects", slug, "attributes"]) if object(slug).is_some() => {
                let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
                let number = |name: &str| query.get(name).and_then(|value| value.parse().ok());
                let all = state.workspace["attributes"][*slug]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let page = window(all, number("offset").unwrap_or(0), number("limit"));
                ok(&json!({ "data": page }))
            }
            ("POST", ["v2", "objects", slug, "records", "query"]) => match object(slug) {
                Some(object) => ok(&json!({
                    "data": query(
                        state.records.get(&object).cloned().unwrap_or_default(),
                        body.unwrap_or(&Value::Null),
                    )
                })),
                None => not_found(),
            },
            _ => not_found(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// A records query: the `created_at` filter, then the `created_at` sort
/// (stable, so records created together keep their order), then the page.
fn query(mut records: Vec<Value>, body: &Value) -> Vec<Value> {
    let created = |record: &Value| record["created_at"].as_str().and_then(timestamp);
    if let Some(bounds) = body["filter"]["created_at"].as_object() {
        records.retain(|record| {
            let Some(at) = created(record) else {
                return false;
            };
            bounds.iter().all(|(operator, bound)| {
                let Some(bound) = bound.as_str().and_then(timestamp) else {
                    return false;
                };
                match operator.as_str() {
                    "$eq" => at == bound,
                    "$gte" => at >= bound,
                    "$gt" => at > bound,
                    "$lte" => at <= bound,
                    "$lt" => at < bound,
                    _ => false,
                }
            })
        });
    }
    for sort in body["sorts"].as_array().into_iter().flatten().rev() {
        if sort["attribute"] == "created_at" {
            records.sort_by_key(created);
            if sort["direction"] == "desc" {
                records.reverse();
            }
        }
    }
    let number = |name: &str| {
        body[name]
            .as_u64()
            .and_then(|value| usize::try_from(value).ok())
    };
    window(
        records,
        number("offset").unwrap_or(0),
        Some(number("limit").unwrap_or(DEFAULT_LIMIT)),
    )
}

fn window(items: Vec<Value>, offset: usize, limit: Option<usize>) -> Vec<Value> {
    items
        .into_iter()
        .skip(offset)
        .take(limit.unwrap_or(usize::MAX))
        .collect()
}

fn company(template: &Value, n: u32, created_at: DateTime<Utc>) -> Value {
    let mut company = template.clone();
    let id = AttioStandin::generated_company(n).to_string();
    company["id"]["record_id"] = id.clone().into();
    company["created_at"] = created_at
        .to_rfc3339_opts(SecondsFormat::Nanos, true)
        .into();
    if let Some(url) = company["web_url"].as_str() {
        let base = url.rsplit_once('/').map_or(url, |(base, _)| base);
        company["web_url"] = format!("{base}/{id}").into();
    }
    company["values"]["name"][0]["value"] = format!("Generated company {n}").into();
    company
}

fn generated_at(seconds: i64) -> DateTime<Utc> {
    let from = timestamp(GENERATED_FROM).unwrap_or_default();
    from + chrono::Duration::seconds(seconds)
}

fn timestamp(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|at| at.with_timezone(&Utc))
}

fn ok(body: &Value) -> ApiResponse {
    ApiResponse {
        status: StatusCode::OK,
        headers: http::HeaderMap::new(),
        body: body.to_string(),
    }
}

/// Attio's documented 404 body.
fn not_found() -> ApiResponse {
    ApiResponse {
        status: StatusCode::NOT_FOUND,
        headers: http::HeaderMap::new(),
        body: json!({
            "status_code": 404,
            "type": "invalid_request_error",
            "code": "not_found",
            "message": "Not found (stand-in)."
        })
        .to_string(),
    }
}

//! **Attio REST stand-in (synthetic records, Attio's documented shapes) —
//! not Attio.**
//!
//! A fixed synthetic workspace (`standin/workspace.json`: five companies,
//! three people, three deals, two members, five deal stages) answered in the
//! shapes Attio's OpenAPI document gives each read, in the order
//! [`AttioApi`](crate::outbound::client::AttioApi) reads them, for other
//! crates' tests through the connectors fake's `answering_in_turn`. It
//! proves Macro's side end to end, never compatibility with Attio itself.

use connectors::ApiResponse;
use serde_json::{Value, json};

use crate::domain::Object;

#[cfg(test)]
mod test;

/// What the stand-in calls itself everywhere it is seen.
pub const LABEL: &str =
    "Attio REST stand-in (synthetic records, Attio's documented shapes) — not Attio";

/// The synthetic workspace served.
const WORKSPACE: &str = include_str!("standin/workspace.json");

/// The stand-in workspace. Deals are turned on unless set otherwise.
#[derive(Debug, Clone)]
pub struct AttioStandin {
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
        Self { deals: true }
    }

    /// The workspace has not turned deals on: `GET /v2/objects` leaves them
    /// out, so no deals read follows.
    pub fn without_deals(mut self) -> Self {
        self.deals = false;
        self
    }

    /// Every answer one whole read gets, in order. Each list fits one page.
    pub fn responses(&self) -> Vec<ApiResponse> {
        let workspace: Value = match serde_json::from_str(WORKSPACE) {
            Ok(workspace) => workspace,
            Err(error) => panic!("the stand-in workspace is not JSON: {error}"),
        };
        let objects: &[Object] = match self.deals {
            true => &[Object::Companies, Object::People, Object::Deals],
            false => &[Object::Companies, Object::People],
        };
        let listed: Vec<Value> = workspace["objects"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|object| self.deals || object["api_slug"] != Object::Deals.slug())
            .cloned()
            .collect();

        let mut bodies = vec![
            workspace["self"].clone(),
            json!({ "data": listed }),
            json!({ "data": workspace["members"] }),
        ];
        if self.deals {
            bodies.push(json!({ "data": workspace["stages"] }));
        }
        for object in objects {
            bodies.push(json!({ "data": workspace["attributes"][object.slug()] }));
        }
        for object in objects {
            bodies.push(json!({ "data": workspace["records"][object.slug()] }));
        }
        bodies
            .into_iter()
            .map(|body| ApiResponse {
                status: http::StatusCode::OK,
                headers: http::HeaderMap::new(),
                body: body.to_string(),
            })
            .collect()
    }
}

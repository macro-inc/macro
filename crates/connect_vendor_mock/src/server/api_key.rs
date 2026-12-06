//! A REST API that takes only keys its users create (the registry's
//! `[api_key]`): the one read Connect checks a pasted key with. The mock
//! issues one key; that key gets the recorded success, and anything else,
//! the vendor's own OAuth tokens included, gets the recorded refusal.

use axum::response::Response;

use super::{
    http::{self, Incoming},
    state::State,
};
use crate::observation::ApiKeyObservation;

pub(crate) struct KeyApi {
    /// The one key the vendor takes: the profile's prefix and a random tail.
    pub key: String,
    pub observed: ApiKeyObservation,
}

impl KeyApi {
    pub fn new(prefix: &str, observed: ApiKeyObservation) -> Self {
        Self {
            key: format!("{prefix}mock{:032x}", rand::random::<u128>()),
            observed,
        }
    }
}

impl State {
    pub fn api_key(&mut self, request: &Incoming) -> Response {
        let Some(api) = &self.key_api else {
            return http::empty(404);
        };
        if request.method != "GET" {
            return http::method_not_allowed("GET");
        }
        let answer = if request.bearer() == Some(api.key.as_str()) {
            &api.observed.accepted
        } else {
            &api.observed.refused
        };
        let response = http::recorded(answer.status, &answer.body);
        self.recorded.api_key_requests += 1;
        response
    }
}

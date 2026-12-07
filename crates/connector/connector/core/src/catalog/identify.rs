//! `Identify` by JSON pointers.

use async_trait::async_trait;
use bytes::Bytes;
use http::header::{ACCEPT, CONTENT_TYPE};
use serde_json::Value;

use super::template::ValueKind;
use super::{invalid, scalar};
use crate::model::{Account, AccountId, ConnectionConfig, Error, Result};
use crate::provider::{Identify, Identity, Upstream};

/// One request (`GET /v1/users/me`), then JSON pointers into the answer.
pub(crate) struct PointerIdentify {
    pub(crate) method: http::Method,
    pub(crate) path: http::uri::PathAndQuery,
    /// A JSON body to send (hooks only, e.g. a GraphQL query).
    pub(crate) body: Option<Bytes>,
    pub(crate) account_id: String,
    /// Falls back to the account ID when the pointer finds nothing.
    pub(crate) label: String,
    /// Config to save: key, pointer, and the pattern the value must match
    /// (it may later fill a host or a path).
    pub(crate) config: Vec<(String, String, ValueKind)>,
}

#[async_trait]
impl Identify for PointerIdentify {
    async fn identify(
        &self,
        upstream: &dyn Upstream,
        _config: &ConnectionConfig,
    ) -> Result<Identity> {
        let mut req = http::Request::builder()
            .method(self.method.clone())
            .uri(self.path.as_str())
            .header(ACCEPT, "application/json");
        if self.body.is_some() {
            req = req.header(CONTENT_TYPE, "application/json");
        }
        let req = req
            .body(self.body.clone().unwrap_or_default())
            .map_err(|_| Error::Unavailable)?;
        let res = upstream.send(req).await?;
        match res.status().as_u16() {
            401 | 403 => return Err(invalid("the provider did not accept the credential")),
            s if !(200..300).contains(&s) => return Err(Error::Unavailable),
            _ => {}
        }
        let body: Value = serde_json::from_slice(res.body())
            .map_err(|_| invalid("the account answer is not JSON"))?;
        let id = body
            .pointer(&self.account_id)
            .and_then(scalar)
            .ok_or_else(|| invalid(format!("no account ID at {}", self.account_id)))?;
        let label = body
            .pointer(&self.label)
            .and_then(scalar)
            .unwrap_or_else(|| id.clone());
        let mut config = ConnectionConfig::default();
        for (key, pointer, kind) in &self.config {
            let v = body
                .pointer(pointer)
                .and_then(scalar)
                .ok_or_else(|| invalid(format!("no `{key}` at {pointer}")))?;
            kind.checked(key, &v)?;
            config.0.insert(key.clone(), v);
        }
        Ok(Identity {
            account: Account {
                id: AccountId(id),
                label,
            },
            config,
        })
    }
}

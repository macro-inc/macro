//! What the API connectors need from outside: the Slack Homes' store, and
//! each vendor's REST API.
//!
//! The vendor ports are held as `Arc<dyn _>` in [`VendorApis`], so they are
//! object-safe `#[async_trait]` traits (CS-60).

use std::sync::Arc;

use connect_core::domain::Error;
use serde_json::Value;
use url::Url;
use uuid::Uuid;

use super::models::{
    ApsAnswer, ApsError, Download, HighLevelMethod, HomeState, LinkedConnection, PublishError,
    RestError,
};

/// Where Homes keep agents' tool calls and their disconnect links.
#[async_trait::async_trait]
pub trait SlackHomeStore: Send + Sync {
    /// Records a tool call on the user's connection to `app_id`, and keeps
    /// only the newest [`super::models::KEPT_CALLS`]. No connection, nothing recorded.
    async fn record_call(
        &self,
        customer_id: Uuid,
        external_user_id: &str,
        app_id: &str,
        tool: &str,
        ok: bool,
    ) -> Result<(), Error>;
    /// The user's Slack connection and its newest tool calls.
    async fn home_state(
        &self,
        customer_id: Uuid,
        external_user_id: &str,
    ) -> Result<Option<HomeState>, Error>;
    /// A customer's name, which outlives its users' connections.
    async fn customer_name(&self, customer_id: Uuid) -> Result<Option<String>, Error>;
    /// Makes `link_hash` the connection's only disconnect link.
    async fn set_link(&self, connection_id: Uuid, link_hash: &[u8; 32]) -> Result<(), Error>;
    /// The Slack connection whose current disconnect link hashes to `link_hash`.
    async fn linked_connection(
        &self,
        link_hash: &[u8; 32],
    ) -> Result<Option<LinkedConnection>, Error>;
}

/// Google's Drive v3 and Docs v1 APIs. `segments` are path segments under
/// Drive's root, each encoded on its own.
#[async_trait::async_trait]
pub trait DriveApi: Send + Sync {
    /// A read, sent again while Google fails.
    async fn get_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<Value, RestError>;
    /// A create, sent once.
    async fn post_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, RestError>;
    /// An update, sent once.
    async fn patch_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, RestError>;
    /// Docs' `documents.batchUpdate`.
    async fn docs_batch_update(
        &self,
        token: &str,
        document_id: &str,
        body: &Value,
    ) -> Result<Value, RestError>;
    /// A delete (`supportsAllDrives`).
    async fn delete(&self, token: &str, segments: &[&str]) -> Result<(), RestError>;
    /// Up to `limit` bytes of a media or export response.
    async fn download(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        limit: usize,
    ) -> Result<Download, RestError>;
    /// `files.create` with content.
    async fn upload(
        &self,
        token: &str,
        query: &[(&str, &str)],
        metadata: &Value,
        content_type: &str,
        content: &[u8],
    ) -> Result<Value, RestError>;
    /// `files.update` with content.
    async fn update_content(
        &self,
        token: &str,
        file_id: &str,
        query: &[(&str, &str)],
        metadata: &Value,
        content_type: &str,
        content: &[u8],
    ) -> Result<Value, RestError>;
}

/// One of Google's plain JSON REST APIs (Tasks, Meet, Forms, YouTube).
#[async_trait::async_trait]
pub trait GoogleRest: Send + Sync {
    /// A read, sent again while Google fails.
    async fn get_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<Value, RestError>;
    /// A create, sent once.
    async fn post_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, RestError>;
    /// An update, sent once.
    async fn patch_json(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
        body: &Value,
    ) -> Result<Value, RestError>;
    /// A call whose success has no body.
    async fn delete(&self, token: &str, segments: &[&str]) -> Result<(), RestError>;
}

/// Slack's Web API, with a user's token.
#[async_trait::async_trait]
pub trait SlackWeb: Send + Sync {
    /// Calls `method` with `fields` as its form body: Slack's answer when
    /// `ok`.
    async fn call(
        &self,
        token: &str,
        method: &str,
        fields: &[(&str, String)],
    ) -> Result<Value, RestError>;
}

/// Where Slack App Homes are published, with a workspace's bot token.
#[async_trait::async_trait]
pub trait SlackPublisher: Send + Sync {
    /// Publishes `view` as Slack user `user_id`'s App Home.
    async fn publish_home(
        &self,
        bot_token: &str,
        user_id: &str,
        view: &Value,
    ) -> Result<(), PublishError>;
}

/// Autodesk Platform Services: Data Management reads and OSS downloads.
#[async_trait::async_trait]
pub trait Aps: Send + Sync {
    /// The origin calls go to: a signed URL elsewhere must be HTTPS.
    fn base_url(&self) -> &Url;
    /// A GET of `segments`, sent again while APS fails: a 2xx's answer.
    async fn get(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<ApsAnswer, ApsError>;
    /// Up to `limit` bytes from a signed OSS URL, with no token.
    async fn fetch_signed(&self, url: Url, limit: usize) -> Result<Download, ApsError>;
}

/// HighLevel's REST API (v2).
#[async_trait::async_trait]
pub trait HighLevel: Send + Sync {
    /// A read, sent again while HighLevel fails.
    async fn get(
        &self,
        token: &str,
        segments: &[&str],
        query: &[(&str, String)],
    ) -> Result<Value, RestError>;
    /// A write with a JSON body, sent once.
    async fn send(
        &self,
        method: HighLevelMethod,
        token: &str,
        segments: &[&str],
        body: &Value,
    ) -> Result<Value, RestError>;
    /// A Location token for `location_id` from a Company token.
    async fn location_token(
        &self,
        company_token: &str,
        company_id: &str,
        location_id: &str,
    ) -> Result<String, RestError>;
}

/// Every vendor API the tools call, one port each.
#[derive(Clone)]
pub struct VendorApis {
    /// `google_drive`.
    pub drive: Arc<dyn DriveApi>,
    /// `google_tasks`.
    pub tasks: Arc<dyn GoogleRest>,
    /// `google_meet`.
    pub meet: Arc<dyn GoogleRest>,
    /// `google_forms`.
    pub forms: Arc<dyn GoogleRest>,
    /// Drive v3, which `google_forms` lists forms with.
    pub forms_drive: Arc<dyn GoogleRest>,
    /// `youtube`'s Data API.
    pub youtube: Arc<dyn GoogleRest>,
    /// `youtube`'s Analytics API.
    pub youtube_analytics: Arc<dyn GoogleRest>,
    /// `slack`.
    pub slack: Arc<dyn SlackWeb>,
    /// `autodesk`.
    pub autodesk: Arc<dyn Aps>,
    /// `highlevel`.
    pub highlevel: Arc<dyn HighLevel>,
}

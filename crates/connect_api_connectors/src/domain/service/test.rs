use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use connect_core::domain::{
    Error, Grant,
    ports::{Grants, SlackBot, SlackBots},
    vendor::VendorFailure,
};
use serde_json::{Value, json};
use url::Url;
use uuid::Uuid;

use super::{ApiConnectorsService, CallOutcome};
use crate::domain::{
    models::{
        ApsAnswer, ApsError, Download, HighLevelMethod, HomeState, LinkedConnection, PublishError,
        RestError,
    },
    ports::{
        Aps, DriveApi, GoogleRest, HighLevel, SlackHomeStore, SlackPublisher, SlackWeb, VendorApis,
    },
    slack_home::SlackHomes,
};

fn grant(token: &str) -> Grant {
    Grant {
        access_token: token.to_owned(),
        refresh_token: None,
        token_type: "Bearer".to_owned(),
        expires_at: None,
        scopes: Vec::new(),
        refresh_by: None,
    }
}

fn unused<T>() -> Result<T, RestError> {
    Err(RestError::Transport {
        service: "unused",
        failure: VendorFailure::Final,
    })
}

/// Every vendor at once: Drive's reads answer as scripted, in order, and
/// record the token they were sent with; nothing else is called here.
#[derive(Default)]
struct FakeVendor {
    reads: Mutex<VecDeque<Result<Value, RestError>>>,
    tokens: Mutex<Vec<String>>,
}

impl FakeVendor {
    fn answering(reads: impl IntoIterator<Item = Result<Value, RestError>>) -> Arc<Self> {
        Arc::new(Self {
            reads: Mutex::new(reads.into_iter().collect()),
            tokens: Mutex::default(),
        })
    }

    fn tokens(&self) -> Vec<String> {
        self.tokens.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl DriveApi for FakeVendor {
    async fn get_json(
        &self,
        token: &str,
        _: &[&str],
        _: &[(&str, &str)],
    ) -> Result<Value, RestError> {
        self.tokens.lock().unwrap().push(token.to_owned());
        self.reads
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(unused)
    }
    async fn post_json(
        &self,
        _: &str,
        _: &[&str],
        _: &[(&str, &str)],
        _: &Value,
    ) -> Result<Value, RestError> {
        unused()
    }
    async fn patch_json(
        &self,
        _: &str,
        _: &[&str],
        _: &[(&str, &str)],
        _: &Value,
    ) -> Result<Value, RestError> {
        unused()
    }
    async fn docs_batch_update(&self, _: &str, _: &str, _: &Value) -> Result<Value, RestError> {
        unused()
    }
    async fn delete(&self, _: &str, _: &[&str]) -> Result<(), RestError> {
        unused()
    }
    async fn download(
        &self,
        _: &str,
        _: &[&str],
        _: &[(&str, &str)],
        _: usize,
    ) -> Result<Download, RestError> {
        unused()
    }
    async fn upload(
        &self,
        _: &str,
        _: &[(&str, &str)],
        _: &Value,
        _: &str,
        _: &[u8],
    ) -> Result<Value, RestError> {
        unused()
    }
    async fn update_content(
        &self,
        _: &str,
        _: &str,
        _: &[(&str, &str)],
        _: &Value,
        _: &str,
        _: &[u8],
    ) -> Result<Value, RestError> {
        unused()
    }
}

#[async_trait::async_trait]
impl GoogleRest for FakeVendor {
    async fn get_json(&self, _: &str, _: &[&str], _: &[(&str, &str)]) -> Result<Value, RestError> {
        unused()
    }
    async fn post_json(
        &self,
        _: &str,
        _: &[&str],
        _: &[(&str, &str)],
        _: &Value,
    ) -> Result<Value, RestError> {
        unused()
    }
    async fn patch_json(
        &self,
        _: &str,
        _: &[&str],
        _: &[(&str, &str)],
        _: &Value,
    ) -> Result<Value, RestError> {
        unused()
    }
    async fn delete(&self, _: &str, _: &[&str]) -> Result<(), RestError> {
        unused()
    }
}

#[async_trait::async_trait]
impl SlackWeb for FakeVendor {
    async fn call(&self, _: &str, _: &str, _: &[(&str, String)]) -> Result<Value, RestError> {
        unused()
    }
}

#[async_trait::async_trait]
impl Aps for FakeVendor {
    fn base_url(&self) -> &Url {
        unimplemented!("not called here")
    }
    async fn get(&self, _: &str, _: &[&str], _: &[(&str, &str)]) -> Result<ApsAnswer, ApsError> {
        Err(ApsError::Unreachable { transient: false })
    }
    async fn fetch_signed(&self, _: Url, _: usize) -> Result<Download, ApsError> {
        Err(ApsError::Unreachable { transient: false })
    }
}

#[async_trait::async_trait]
impl HighLevel for FakeVendor {
    async fn get(&self, _: &str, _: &[&str], _: &[(&str, String)]) -> Result<Value, RestError> {
        unused()
    }
    async fn send(
        &self,
        _: HighLevelMethod,
        _: &str,
        _: &[&str],
        _: &Value,
    ) -> Result<Value, RestError> {
        unused()
    }
    async fn location_token(&self, _: &str, _: &str, _: &str) -> Result<String, RestError> {
        unused()
    }
}

fn vendors(vendor: &Arc<FakeVendor>) -> VendorApis {
    VendorApis {
        drive: vendor.clone(),
        tasks: vendor.clone(),
        meet: vendor.clone(),
        forms: vendor.clone(),
        forms_drive: vendor.clone(),
        youtube: vendor.clone(),
        youtube_analytics: vendor.clone(),
        slack: vendor.clone(),
        autodesk: vendor.clone(),
        highlevel: vendor.clone(),
    }
}

/// Grants with scripted recoveries, recording what the service asked.
#[derive(Default)]
struct FakeGrants {
    recoveries: Mutex<VecDeque<Result<Option<Grant>, Error>>>,
    exports: Mutex<u32>,
    /// (rejected token, already_retried)
    recover_calls: Mutex<Vec<(String, bool)>>,
    tool_calls: Mutex<Vec<(String, bool)>>,
}

impl FakeGrants {
    fn recovering(recoveries: impl IntoIterator<Item = Result<Option<Grant>, Error>>) -> Arc<Self> {
        Arc::new(Self {
            recoveries: Mutex::new(recoveries.into_iter().collect()),
            ..Self::default()
        })
    }

    fn tool_calls(&self) -> Vec<(String, bool)> {
        self.tool_calls.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl Grants for FakeGrants {
    async fn mcp_url(&self, _: Uuid, _: &str, _: &str) -> Result<String, Error> {
        Err(Error::NotFound)
    }

    async fn mcp_grant(&self, _: Uuid, _: &str, _: &str) -> Result<Grant, Error> {
        Err(Error::NotFound)
    }

    async fn export(&self, _: Uuid, _: &str, _: &str) -> Result<Grant, Error> {
        *self.exports.lock().unwrap() += 1;
        Ok(grant("first"))
    }

    async fn recover_vendor_unauthorized(
        &self,
        _: Uuid,
        _: &str,
        _: &str,
        rejected_access_token: &str,
        can_retry: bool,
        already_retried: bool,
    ) -> Result<Option<Grant>, Error> {
        assert!(
            can_retry,
            "an API connector's call can always be sent again"
        );
        self.recover_calls
            .lock()
            .unwrap()
            .push((rejected_access_token.to_owned(), already_retried));
        self.recoveries
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Ok(None))
    }

    async fn record_tool_call(&self, _: Uuid, _: &str, _: &str, tool: &str, ok: bool) {
        self.tool_calls.lock().unwrap().push((tool.to_owned(), ok));
    }
}

async fn call(
    vendor: &Arc<FakeVendor>,
    grants: &Arc<FakeGrants>,
    homes: Option<SlackHomes>,
    name: &str,
) -> CallOutcome {
    let service = ApiConnectorsService::new(vendors(vendor), grants.clone(), homes);
    let session = service
        .open(Uuid::nil(), "user-a", "google_drive")
        .await
        .unwrap();
    service
        .call_tool(
            Uuid::nil(),
            "user-a",
            "google_drive",
            session,
            name,
            &json!({"fileId": "a"}),
        )
        .await
}

const TOOL: &str = "get_file_metadata";

#[tokio::test]
async fn a_stale_token_is_refreshed_once_and_the_call_sent_again() {
    let vendor = FakeVendor::answering([Err(RestError::Unauthorized), Ok(json!({"id": "a"}))]);
    let grants = FakeGrants::recovering([Ok(Some(grant("second")))]);
    let outcome = call(&vendor, &grants, None, TOOL).await;
    assert!(matches!(outcome, CallOutcome::Tool(Ok(ref file)) if file["id"] == "a"));
    assert_eq!(vendor.tokens(), ["first", "second"]);
    assert_eq!(
        *grants.recover_calls.lock().unwrap(),
        [("first".to_owned(), false)]
    );
    assert_eq!(grants.tool_calls(), [(TOOL.to_owned(), true)]);
}

#[tokio::test]
async fn a_second_stale_token_with_nothing_to_refresh_needs_reauth() {
    let vendor =
        FakeVendor::answering([Err(RestError::Unauthorized), Err(RestError::Unauthorized)]);
    let grants = FakeGrants::recovering([Ok(Some(grant("second"))), Ok(None)]);
    let outcome = call(&vendor, &grants, None, TOOL).await;
    assert!(matches!(outcome, CallOutcome::Failed(Error::NeedsReauth)));
    assert_eq!(
        *grants.recover_calls.lock().unwrap(),
        [("first".to_owned(), false), ("second".to_owned(), true)]
    );
    assert_eq!(grants.tool_calls(), [(TOOL.to_owned(), false)]);
}

#[tokio::test]
async fn a_failed_refresh_is_the_calls_error() {
    let vendor = FakeVendor::answering([Err(RestError::Unauthorized)]);
    let grants = FakeGrants::recovering([Err(Error::OAuth)]);
    let outcome = call(&vendor, &grants, None, TOOL).await;
    assert!(matches!(outcome, CallOutcome::Failed(Error::OAuth)));
    assert_eq!(vendor.tokens(), ["first"]);
    assert_eq!(grants.tool_calls(), [(TOOL.to_owned(), false)]);
}

#[tokio::test]
async fn a_tools_failure_goes_back_in_its_words_and_is_recorded() {
    let vendor = FakeVendor::answering([Err(RestError::Api {
        service: "Google Drive API",
        status: 404,
        message: "File not found".to_owned(),
    })]);
    let grants = FakeGrants::recovering([]);
    let outcome = call(&vendor, &grants, None, TOOL).await;
    match outcome {
        CallOutcome::Tool(Err(text)) => {
            assert_eq!(text, "Google Drive API returned 404: File not found");
        }
        other => panic!("{other:?}"),
    }
    assert!(grants.recover_calls.lock().unwrap().is_empty());
    assert_eq!(grants.tool_calls(), [(TOOL.to_owned(), false)]);
}

#[tokio::test]
async fn an_unknown_tool_calls_and_records_nothing() {
    let vendor = FakeVendor::answering([]);
    let grants = FakeGrants::recovering([]);
    let outcome = call(&vendor, &grants, None, "delete_file").await;
    assert!(matches!(outcome, CallOutcome::UnknownTool));
    assert!(vendor.tokens().is_empty());
    assert!(grants.tool_calls().is_empty());
}

#[tokio::test]
async fn an_unknown_app_is_not_found_before_any_grant_is_read() {
    let vendor = FakeVendor::answering([]);
    let grants = FakeGrants::recovering([]);
    let service = ApiConnectorsService::new(vendors(&vendor), grants.clone(), None);
    assert!(matches!(
        service.open(Uuid::nil(), "user-a", "linear").await,
        Err(Error::NotFound)
    ));
    assert_eq!(*grants.exports.lock().unwrap(), 0);
    assert!(
        service
            .open(Uuid::nil(), "user-a", "google_drive")
            .await
            .is_ok()
    );
    assert_eq!(*grants.exports.lock().unwrap(), 1);
}

#[tokio::test]
async fn a_session_lists_its_servers_tools() {
    let vendor = FakeVendor::answering([]);
    let grants = FakeGrants::recovering([]);
    let service = ApiConnectorsService::new(vendors(&vendor), grants, None);
    let session = service
        .open(Uuid::nil(), "user-a", "google_drive")
        .await
        .unwrap();
    assert!(
        service
            .tools(&session)
            .iter()
            .any(|tool| tool["name"] == TOOL)
    );
    assert_eq!(
        service.server_info(&session)["name"],
        "macro-connect-google-drive"
    );
}

/// A Home store that tells the test each tool call it records.
struct RecordingStore(tokio::sync::mpsc::UnboundedSender<(String, bool)>);

#[async_trait::async_trait]
impl SlackHomeStore for RecordingStore {
    async fn record_call(
        &self,
        _: Uuid,
        _: &str,
        _: &str,
        tool: &str,
        ok: bool,
    ) -> Result<(), Error> {
        let _ = self.0.send((tool.to_owned(), ok));
        Ok(())
    }
    async fn home_state(&self, _: Uuid, _: &str) -> Result<Option<HomeState>, Error> {
        Ok(None)
    }
    async fn customer_name(&self, _: Uuid) -> Result<Option<String>, Error> {
        Ok(None)
    }
    async fn set_link(&self, _: Uuid, _: &[u8; 32]) -> Result<(), Error> {
        Ok(())
    }
    async fn linked_connection(&self, _: &[u8; 32]) -> Result<Option<LinkedConnection>, Error> {
        Ok(None)
    }
}

struct NoPublisher;

#[async_trait::async_trait]
impl SlackPublisher for NoPublisher {
    async fn publish_home(&self, _: &str, _: &str, _: &Value) -> Result<(), PublishError> {
        Ok(())
    }
}

struct NoBots;

#[async_trait::async_trait]
impl SlackBots for NoBots {
    async fn slack_bot(&self, _: Uuid, _: &str) -> Result<Option<SlackBot>, Error> {
        Ok(None)
    }
    async fn forget_slack_bot(&self, _: Uuid) -> Result<(), Error> {
        Ok(())
    }
}

#[tokio::test]
async fn every_recorded_call_reaches_the_slack_home_too() {
    let (sender, mut recorded) = tokio::sync::mpsc::unbounded_channel();
    let homes = SlackHomes::new(
        Arc::new(RecordingStore(sender)),
        Arc::new(NoPublisher),
        Arc::new(NoBots),
        &Url::parse("https://connect.example/").unwrap(),
    );
    let vendor = FakeVendor::answering([Ok(json!({"id": "a"}))]);
    let grants = FakeGrants::recovering([]);
    call(&vendor, &grants, Some(homes.clone()), TOOL).await;
    assert_eq!(recorded.recv().await, Some((TOOL.to_owned(), true)));
    call(&vendor, &grants, Some(homes), "delete_file").await;
    assert_eq!(grants.tool_calls(), [(TOOL.to_owned(), true)]);
    assert!(recorded.try_recv().is_err());
}

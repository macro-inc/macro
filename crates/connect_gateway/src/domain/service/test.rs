use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use connect_core::domain::{Error, Grant, ports::Grants};
use connect_registry::{Connector, Status, all_apps};
use uuid::Uuid;

use super::GatewayService;
use crate::domain::{
    ForwardBody, McpMethod, McpRequest, ProxyError, Route, VendorMcpPort, VendorUnreachable,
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

/// One send the fake vendor saw.
#[derive(Debug, PartialEq, Eq)]
struct Sent {
    token: String,
    body: Option<Bytes>,
    attempt: u8,
}

/// A vendor answering with scripted statuses, in order.
#[derive(Default)]
struct FakeVendor {
    answers: Mutex<VecDeque<Result<u16, VendorUnreachable>>>,
    sent: Mutex<Vec<Sent>>,
}

impl FakeVendor {
    fn answering(answers: impl IntoIterator<Item = Result<u16, VendorUnreachable>>) -> Self {
        Self {
            answers: Mutex::new(answers.into_iter().collect()),
            sent: Mutex::default(),
        }
    }
}

impl VendorMcpPort for Arc<FakeVendor> {
    type Forwarded = ();
    type Stream = ();
    type Answer = u16;

    async fn send(
        &self,
        _: &(),
        _: &str,
        access_token: &str,
        body: ForwardBody<()>,
        attempt: u8,
    ) -> Result<u16, VendorUnreachable> {
        self.sent.lock().unwrap().push(Sent {
            token: access_token.to_owned(),
            body: match body {
                ForwardBody::Replayable(bytes) => Some(bytes),
                ForwardBody::Streaming(()) => None,
            },
            attempt,
        });
        self.answers.lock().unwrap().pop_front().unwrap_or(Ok(200))
    }

    fn status(answer: &u16) -> u16 {
        *answer
    }
}

/// Grants with scripted recoveries, recording what the gateway asked.
#[derive(Default)]
struct FakeGrants {
    recoveries: Mutex<VecDeque<Result<Option<Grant>, Error>>>,
    /// (rejected token, can_retry, already_retried)
    recover_calls: Mutex<Vec<(String, bool, bool)>>,
    tool_calls: Mutex<Vec<(String, bool)>>,
}

impl FakeGrants {
    fn recovering(recoveries: impl IntoIterator<Item = Result<Option<Grant>, Error>>) -> Self {
        Self {
            recoveries: Mutex::new(recoveries.into_iter().collect()),
            ..Self::default()
        }
    }
}

#[async_trait::async_trait]
impl Grants for FakeGrants {
    async fn mcp_url(&self, _: Uuid, _: &str, _: &str) -> Result<String, Error> {
        Ok("https://vendor.example/mcp".to_owned())
    }

    async fn mcp_grant(&self, _: Uuid, _: &str, _: &str) -> Result<Grant, Error> {
        Ok(grant("first"))
    }

    async fn export(&self, _: Uuid, _: &str, _: &str) -> Result<Grant, Error> {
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
        self.recover_calls.lock().unwrap().push((
            rejected_access_token.to_owned(),
            can_retry,
            already_retried,
        ));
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

struct Run {
    vendor: Arc<FakeVendor>,
    grants: Arc<FakeGrants>,
    result: Result<u16, ProxyError>,
}

const TOOLS_CALL: &[u8] =
    br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search"}}"#;

async fn proxy(
    vendor: FakeVendor,
    grants: FakeGrants,
    method: McpMethod,
    body: ForwardBody<()>,
) -> Run {
    let vendor = Arc::new(vendor);
    let grants = Arc::new(grants);
    let service = GatewayService::new(&[], grants.clone(), vendor.clone());
    let result = service
        .proxy(
            Uuid::nil(),
            "user-a",
            "linear",
            "https://vendor.example/mcp",
            McpRequest {
                method,
                forwarded: (),
                body,
            },
        )
        .await;
    Run {
        vendor,
        grants,
        result,
    }
}

fn post(body: &'static [u8]) -> ForwardBody<()> {
    ForwardBody::Replayable(Bytes::from_static(body))
}

fn tokens(run: &Run) -> Vec<(String, u8)> {
    run.vendor
        .sent
        .lock()
        .unwrap()
        .iter()
        .map(|sent| (sent.token.clone(), sent.attempt))
        .collect()
}

#[tokio::test]
async fn a_401_then_200_replays_the_same_body_once_with_the_new_token() {
    let run = proxy(
        FakeVendor::answering([Ok(401), Ok(200)]),
        FakeGrants::recovering([Ok(Some(grant("second")))]),
        McpMethod::Post,
        post(TOOLS_CALL),
    )
    .await;
    assert_eq!(*run.result.as_ref().unwrap(), 200);
    let sent = run.vendor.sent.lock().unwrap();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].body, sent[1].body);
    assert_eq!(sent[1].body.as_deref(), Some(TOOLS_CALL));
    drop(sent);
    assert_eq!(
        tokens(&run),
        [("first".to_owned(), 1), ("second".to_owned(), 2)]
    );
    assert_eq!(
        *run.grants.recover_calls.lock().unwrap(),
        [("first".to_owned(), true, false)]
    );
}

#[tokio::test]
async fn a_second_401_asks_again_as_already_retried_and_its_error_goes_back() {
    let run = proxy(
        FakeVendor::answering([Ok(401), Ok(401)]),
        FakeGrants::recovering([Ok(Some(grant("second"))), Err(Error::NeedsReauth)]),
        McpMethod::Post,
        post(TOOLS_CALL),
    )
    .await;
    assert!(matches!(
        run.result,
        Err(ProxyError::Domain(Error::NeedsReauth))
    ));
    assert_eq!(
        *run.grants.recover_calls.lock().unwrap(),
        [
            ("first".to_owned(), true, false),
            ("second".to_owned(), true, true)
        ]
    );
}

#[tokio::test]
async fn a_failed_refresh_answers_with_its_error_and_sends_nothing_more() {
    let run = proxy(
        FakeVendor::answering([Ok(401)]),
        FakeGrants::recovering([Err(Error::OAuth)]),
        McpMethod::Post,
        post(TOOLS_CALL),
    )
    .await;
    assert!(matches!(run.result, Err(ProxyError::Domain(Error::OAuth))));
    assert_eq!(tokens(&run), [("first".to_owned(), 1)]);
}

#[tokio::test]
async fn a_401_with_nothing_to_refresh_goes_back_as_it_is() {
    let run = proxy(
        FakeVendor::answering([Ok(401)]),
        FakeGrants::recovering([Ok(None)]),
        McpMethod::Post,
        post(TOOLS_CALL),
    )
    .await;
    assert_eq!(*run.result.as_ref().unwrap(), 401);
    assert_eq!(
        *run.grants.tool_calls.lock().unwrap(),
        [("search".to_owned(), false)]
    );
}

#[tokio::test]
async fn a_delete_401_never_refreshes() {
    let run = proxy(
        FakeVendor::answering([Ok(401)]),
        FakeGrants::recovering([Ok(Some(grant("second")))]),
        McpMethod::Delete,
        post(b""),
    )
    .await;
    assert_eq!(*run.result.as_ref().unwrap(), 401);
    assert!(run.grants.recover_calls.lock().unwrap().is_empty());
    assert_eq!(tokens(&run).len(), 1);
}

#[tokio::test]
async fn a_streamed_body_401_asks_for_no_retry_and_goes_back() {
    let run = proxy(
        FakeVendor::answering([Ok(401)]),
        FakeGrants::recovering([Ok(None)]),
        McpMethod::Post,
        ForwardBody::Streaming(()),
    )
    .await;
    assert_eq!(*run.result.as_ref().unwrap(), 401);
    assert_eq!(
        *run.grants.recover_calls.lock().unwrap(),
        [("first".to_owned(), false, false)]
    );
}

#[tokio::test]
async fn a_new_token_for_a_streamed_body_is_an_error_not_a_resend() {
    let run = proxy(
        FakeVendor::answering([Ok(401)]),
        FakeGrants::recovering([Ok(Some(grant("second")))]),
        McpMethod::Post,
        ForwardBody::Streaming(()),
    )
    .await;
    assert!(matches!(run.result, Err(ProxyError::NothingToReplay)));
    assert_eq!(tokens(&run).len(), 1);
}

#[tokio::test]
async fn an_unreachable_vendor_is_a_vendor_error() {
    let run = proxy(
        FakeVendor::answering([Err(VendorUnreachable)]),
        FakeGrants::default(),
        McpMethod::Post,
        post(TOOLS_CALL),
    )
    .await;
    assert!(matches!(run.result, Err(ProxyError::VendorUnreachable)));
    assert!(run.grants.recover_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_tools_call_to_an_unreachable_vendor_is_recorded_as_failed() {
    let run = proxy(
        FakeVendor::answering([Err(VendorUnreachable)]),
        FakeGrants::default(),
        McpMethod::Post,
        post(TOOLS_CALL),
    )
    .await;
    assert!(matches!(run.result, Err(ProxyError::VendorUnreachable)));
    assert_eq!(
        *run.grants.tool_calls.lock().unwrap(),
        [("search".to_owned(), false)]
    );
}

#[tokio::test]
async fn a_tools_call_whose_refresh_fails_is_recorded_as_failed() {
    let run = proxy(
        FakeVendor::answering([Ok(401)]),
        FakeGrants::recovering([Err(Error::NeedsReauth)]),
        McpMethod::Post,
        post(TOOLS_CALL),
    )
    .await;
    assert!(matches!(
        run.result,
        Err(ProxyError::Domain(Error::NeedsReauth))
    ));
    assert_eq!(
        *run.grants.tool_calls.lock().unwrap(),
        [("search".to_owned(), false)]
    );
}

#[tokio::test]
async fn a_tools_call_records_its_tool_and_whether_it_went_through() {
    let ok = proxy(
        FakeVendor::answering([Ok(200)]),
        FakeGrants::default(),
        McpMethod::Post,
        post(TOOLS_CALL),
    )
    .await;
    assert_eq!(
        *ok.grants.tool_calls.lock().unwrap(),
        [("search".to_owned(), true)]
    );
    let refused = proxy(
        FakeVendor::answering([Ok(500)]),
        FakeGrants::default(),
        McpMethod::Post,
        post(TOOLS_CALL),
    )
    .await;
    assert_eq!(*refused.result.as_ref().unwrap(), 500);
    assert_eq!(
        *refused.grants.tool_calls.lock().unwrap(),
        [("search".to_owned(), false)]
    );
}

#[tokio::test]
async fn other_methods_record_no_tool_call() {
    let list = proxy(
        FakeVendor::default(),
        FakeGrants::default(),
        McpMethod::Post,
        post(br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#),
    )
    .await;
    assert!(list.grants.tool_calls.lock().unwrap().is_empty());
    let get = proxy(
        FakeVendor::default(),
        FakeGrants::default(),
        McpMethod::Get,
        post(b""),
    )
    .await;
    assert_eq!(*get.result.as_ref().unwrap(), 200);
    assert!(get.grants.tool_calls.lock().unwrap().is_empty());
}

#[test]
fn connect_answers_only_live_api_connector_apps() {
    let apps = all_apps().unwrap();
    let service = GatewayService::new(
        apps,
        Arc::new(FakeGrants::default()),
        Arc::new(FakeVendor::default()),
    );
    let live_api = apps
        .iter()
        .find(|app| app.connector == Connector::Api && app.status == Status::Live)
        .expect("a live API connector");
    assert_eq!(service.route(live_api.id.as_str()), Route::ApiConnector);
    let vendor = apps
        .iter()
        .find(|app| app.connector != Connector::Api)
        .expect("a vendor MCP app");
    assert_eq!(service.route(vendor.id.as_str()), Route::Vendor);
    for app in apps
        .iter()
        .filter(|app| app.connector == Connector::Api && app.status != Status::Live)
    {
        assert_eq!(
            service.route(app.id.as_str()),
            Route::Vendor,
            "{}",
            app.id.as_str()
        );
    }
    assert_eq!(service.route("no_such_app"), Route::Vendor);
}

#[test]
fn the_span_values_are_unchanged() {
    use crate::domain::RefreshRetry;
    let values: Vec<&str> = [
        RefreshRetry::None,
        RefreshRetry::Success,
        RefreshRetry::SecondUnauthorized,
        RefreshRetry::RefreshFailed,
        RefreshRetry::BodyTooLarge,
        RefreshRetry::VendorError,
    ]
    .into_iter()
    .map(<&str>::from)
    .collect();
    assert_eq!(
        values,
        [
            "none",
            "success",
            "second_401",
            "refresh_failed",
            "body_too_large",
            "vendor_error"
        ]
    );
    assert_eq!(<&str>::from(Route::ApiConnector), "api_connector");
    assert_eq!(<&str>::from(Route::Vendor), "vendor");
}

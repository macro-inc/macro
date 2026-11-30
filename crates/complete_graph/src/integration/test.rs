use std::sync::{Arc, Mutex};

use async_graphql::futures_util::StreamExt as _;
use integration_realtime::{ConnectOutcome, ConnectResultStream, ConnectResultsMissed};
use macro_user_id::user_id::MacroUserIdStr;

use super::*;

const VIEWER: &str = "macro|viewer@example.com";
const SUBSCRIPTION: &str =
    "subscription { integrationConnectResults { connectorKey outcome reason } }";

/// Records who subscribed and replays fixed results to them.
#[derive(Clone, Default)]
struct FixedResults {
    subscribed: Arc<Mutex<Vec<String>>>,
}

impl ConnectResultSubscriptions for FixedResults {
    fn subscribe(&self, user_id: MacroUserIdStr<'static>) -> ConnectResultStream {
        self.subscribed
            .lock()
            .expect("subscribed lock")
            .push(user_id.as_ref().to_owned());
        let result = ConnectFinishedMetadata {
            user_id,
            connector_key: "app/slack".to_owned(),
            outcome: ConnectOutcome::Rejected,
            reason: Some("access_denied".to_owned()),
        };
        async_graphql::futures_util::stream::iter([
            Ok(result),
            Err(ConnectResultsMissed::Lagged { skipped: 2 }),
        ])
        .boxed()
    }
}

fn viewer() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(VIEWER).expect("valid user id")
}

#[tokio::test]
async fn subscribes_the_authenticated_user_and_errors_after_missed_results() {
    let results = FixedResults::default();
    let request = async_graphql::Request::new(SUBSCRIPTION)
        .data(viewer())
        .data(integration_connect_results(results.clone()));

    let responses = crate::build_schema()
        .execute_stream(request)
        .collect::<Vec<_>>()
        .await;

    assert_eq!(
        *results.subscribed.lock().expect("subscribed lock"),
        vec![VIEWER.to_owned()]
    );
    assert_eq!(responses.len(), 2);
    assert!(responses[0].errors.is_empty(), "{:?}", responses[0].errors);
    assert_eq!(
        responses[0].data.clone().into_json().expect("json data"),
        serde_json::json!({
            "integrationConnectResults": {
                "connectorKey": "app/slack",
                "outcome": "REJECTED",
                "reason": "access_denied",
            }
        })
    );
    assert!(!responses[1].errors.is_empty());
}

#[tokio::test]
async fn refuses_an_unauthenticated_subscriber() {
    let results = FixedResults::default();
    let request = async_graphql::Request::new(SUBSCRIPTION)
        .data(integration_connect_results(results.clone()));

    let responses = crate::build_schema()
        .execute_stream(request)
        .collect::<Vec<_>>()
        .await;

    assert!(
        results
            .subscribed
            .lock()
            .expect("subscribed lock")
            .is_empty()
    );
    assert_eq!(responses.len(), 1);
    assert!(!responses[0].errors.is_empty());
}

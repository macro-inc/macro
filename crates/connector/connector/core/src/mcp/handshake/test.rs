use std::sync::Mutex;

use async_trait::async_trait;

use super::*;
use crate::mcp::account::Named;
use crate::model::Scope;

/// A server answering each request by its JSON-RPC method (or `DELETE`),
/// recording what it was sent.
#[derive(Default)]
struct Server {
    answers: Vec<(&'static str, http::Response<Bytes>)>,
    seen: Mutex<Vec<http::Request<Bytes>>>,
}

impl Server {
    fn answer(mut self, method: &'static str, res: http::Response<Bytes>) -> Self {
        self.answers.push((method, res));
        self
    }

    fn seen(&self) -> Vec<(String, Option<String>, Option<String>)> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .map(|r| {
                let h = |n: &str| r.headers().get(n).map(|v| v.to_str().unwrap().to_owned());
                (method_of(r), h(SESSION_HEADER), h(VERSION_HEADER))
            })
            .collect()
    }
}

fn method_of(r: &http::Request<Bytes>) -> String {
    if r.method() == http::Method::DELETE {
        return "DELETE".into();
    }
    let v: Value = serde_json::from_slice(r.body()).unwrap();
    v["method"].as_str().unwrap().to_owned()
}

#[async_trait]
impl Upstream for Server {
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        let method = method_of(&req);
        self.seen.lock().unwrap().push(req);
        let res = self
            .answers
            .iter()
            .find(|(m, _)| *m == method)
            .map(|(_, r)| r.clone())
            .unwrap_or_else(|| reply(404, &[], ""));
        Ok(res)
    }
}

fn reply(status: u16, headers: &[(&str, &str)], body: &str) -> http::Response<Bytes> {
    let mut b = http::Response::builder().status(status);
    for (k, v) in headers {
        b = b.header(*k, *v);
    }
    b.body(Bytes::from(body.to_owned())).unwrap()
}

const INIT_RESULT: &str = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{},"serverInfo":{"name":"x","version":"1"}}}"#;

fn owned(m: &str, s: Option<&str>, v: Option<&str>) -> (String, Option<String>, Option<String>) {
    (m.to_owned(), s.map(str::to_owned), v.map(str::to_owned))
}

#[tokio::test]
async fn a_stateful_server_gets_the_whole_handshake_in_its_session() {
    let sse = format!("event: message\ndata: {INIT_RESULT}\n\n");
    let server = Server::default()
        .answer(
            "initialize",
            reply(
                200,
                &[
                    ("content-type", "text/event-stream"),
                    (SESSION_HEADER, "s-1"),
                ],
                &sse,
            ),
        )
        .answer("notifications/initialized", reply(202, &[], ""))
        .answer("DELETE", reply(204, &[], ""));
    prove_token(&server, None).await.unwrap();
    assert_eq!(
        server.seen(),
        vec![
            owned("initialize", None, None),
            owned("notifications/initialized", Some("s-1"), Some("2025-06-18")),
            owned("DELETE", Some("s-1"), Some("2025-06-18")),
        ]
    );
    let first = server.seen.lock().unwrap()[0].clone();
    let body: Value = serde_json::from_slice(first.body()).unwrap();
    assert_eq!(body["params"]["protocolVersion"], INITIALIZE_VERSION);
    assert!(body["params"]["clientInfo"]["name"].is_string());
}

#[tokio::test]
async fn a_stateless_server_is_not_sent_a_delete() {
    let server = Server::default()
        .answer(
            "initialize",
            reply(200, &[("content-type", "application/json")], INIT_RESULT),
        )
        .answer("notifications/initialized", reply(202, &[], ""));
    prove_token(&server, None).await.unwrap();
    assert_eq!(
        server.seen(),
        vec![
            owned("initialize", None, None),
            owned("notifications/initialized", None, Some("2025-06-18")),
        ]
    );
}

#[tokio::test]
async fn a_failed_notification_or_delete_still_proves_the_token() {
    let server = Server::default().answer(
        "initialize",
        reply(200, &[(SESSION_HEADER, "s-1")], INIT_RESULT),
    );
    prove_token(&server, None).await.unwrap();
    assert_eq!(server.seen().len(), 3);
}

#[tokio::test]
async fn a_server_without_initialize_is_proven_with_server_discover() {
    let server = Server::default()
        .answer("initialize", reply(400, &[], ""))
        .answer("server/discover", reply(200, &[], INIT_RESULT));
    prove_token(&server, None).await.unwrap();
    let methods: Vec<String> = server.seen().into_iter().map(|s| s.0).collect();
    assert_eq!(methods, ["initialize", "server/discover"]);
}

#[tokio::test]
async fn refusals_mean_what_their_status_says() {
    let one = |res: http::Response<Bytes>| async move {
        let server = Server::default()
            .answer("initialize", res.clone())
            .answer("server/discover", res);
        prove_token(&server, None).await.unwrap_err()
    };
    assert!(matches!(
        one(reply(401, &[(SESSION_HEADER, "s")], "")).await,
        Error::Invalid(_)
    ));
    assert!(matches!(one(reply(403, &[], "")).await, Error::Invalid(_)));
    assert_eq!(
        one(reply(
            403,
            &[(
                "www-authenticate",
                r#"Bearer error="insufficient_scope", scope="a b""#
            )],
            ""
        ))
        .await,
        Error::MissingScope {
            needed: vec![Scope("a".into()), Scope("b".into())]
        }
    );
    assert_eq!(
        one(reply(429, &[("retry-after", "7")], "")).await,
        Error::RateLimited {
            retry_after_secs: 7
        }
    );
    assert_eq!(
        one(reply(429, &[], "")).await,
        Error::RateLimited {
            retry_after_secs: DEFAULT_RETRY_AFTER_SECS
        }
    );
    assert_eq!(one(reply(503, &[], "")).await, Error::Unavailable);
    assert!(matches!(one(reply(400, &[], "")).await, Error::Invalid(_)));
}

#[tokio::test]
async fn an_auth_refusal_of_initialize_is_final() {
    let server = Server::default()
        .answer("initialize", reply(401, &[], ""))
        .answer("server/discover", reply(200, &[], ""));
    assert!(prove_token(&server, None).await.is_err());
    assert_eq!(server.seen().len(), 1, "no fallback past a refused token");
}

#[test]
fn initialized_reads_json_and_sse_answers() {
    let json = reply(200, &[(SESSION_HEADER, "s-9")], INIT_RESULT);
    assert_eq!(
        initialized(&json),
        Initialized {
            session: Some("s-9".into()),
            version: Some("2025-06-18".into())
        }
    );
    // A notification event first, then the answer split over data lines.
    let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/message\"}\n\n\
               data:{\"jsonrpc\":\"2.0\",\"id\":1,\n\
               data: \"result\":{\"protocolVersion\":\"2025-03-26\"}}\n\n";
    assert_eq!(
        initialized(&reply(200, &[], sse)),
        Initialized {
            session: None,
            version: Some("2025-03-26".into())
        }
    );
    assert_eq!(
        initialized(&reply(200, &[(SESSION_HEADER, "")], "not json")),
        Initialized {
            session: None,
            version: None
        }
    );
}

fn tool(account_id: &str, label: &str) -> IdentifyTool {
    IdentifyTool {
        name: "get_me".into(),
        arguments: serde_json::Map::new(),
        account_id: account_id.into(),
        label: label.into(),
    }
}

fn tool_result(result: serde_json::Value) -> http::Response<Bytes> {
    let body = serde_json::json!({ "jsonrpc": "2.0", "id": 2, "result": result });
    reply(
        200,
        &[("content-type", "text/event-stream")],
        &format!("event: message\ndata: {body}\n\n"),
    )
}

fn stateful() -> Server {
    Server::default()
        .answer(
            "initialize",
            reply(200, &[(SESSION_HEADER, "s-1")], INIT_RESULT),
        )
        .answer("notifications/initialized", reply(202, &[], ""))
        .answer("DELETE", reply(204, &[], ""))
}

#[tokio::test]
async fn the_identify_tool_runs_in_the_session_before_it_ends() {
    let text = serde_json::json!({ "login": "octo", "id": 42 }).to_string();
    let server = stateful().answer(
        "tools/call",
        tool_result(serde_json::json!({ "content": [{ "type": "text", "text": text }] })),
    );
    let named = prove_token(&server, Some(&tool("/id", "/login")))
        .await
        .unwrap();
    assert_eq!(
        named,
        Some(Named {
            id: "42".into(),
            label: "octo".into()
        })
    );
    let seen = server.seen();
    let methods: Vec<&str> = seen.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(
        methods,
        [
            "initialize",
            "notifications/initialized",
            "tools/call",
            "DELETE"
        ]
    );
    assert_eq!(seen[2].1.as_deref(), Some("s-1"), "in the session");
    let call = server.seen.lock().unwrap()[2].clone();
    let body: Value = serde_json::from_slice(call.body()).unwrap();
    assert_eq!(body["params"]["name"], "get_me");
    assert_eq!(body["params"]["arguments"], serde_json::json!({}));
}

#[tokio::test]
async fn structured_content_wins_over_text() {
    let server = stateful().answer(
        "tools/call",
        tool_result(serde_json::json!({
            "structuredContent": { "user": { "id": "u-1", "email": "ada@example.com" } },
            "content": [{ "type": "text", "text": "# not json" }],
        })),
    );
    let named = prove_token(&server, Some(&tool("/user/id", "/user/email")))
        .await
        .unwrap();
    assert_eq!(
        named,
        Some(Named {
            id: "u-1".into(),
            label: "ada@example.com".into()
        })
    );
}

#[tokio::test]
async fn a_failed_or_unreadable_tool_names_no_one_but_the_token_is_proven() {
    for answer in [
        reply(500, &[], ""),
        tool_result(serde_json::json!({ "isError": true, "content": [] })),
        tool_result(serde_json::json!({ "content": [{ "type": "text", "text": "plain" }] })),
        tool_result(serde_json::json!({ "structuredContent": { "other": 1 } })),
    ] {
        let server = stateful().answer("tools/call", answer);
        let named = prove_token(&server, Some(&tool("/id", "/login"))).await;
        assert_eq!(named, Ok(None));
        assert_eq!(
            server.seen().last().map(|s| s.0.clone()).as_deref(),
            Some("DELETE")
        );
    }
    // No label: the ID is the label.
    let server = stateful().answer(
        "tools/call",
        tool_result(serde_json::json!({ "structuredContent": { "id": "u-2" } })),
    );
    let named = prove_token(&server, Some(&tool("/id", "/name")))
        .await
        .unwrap();
    assert_eq!(named.map(|n| n.label), Some("u-2".into()));
}

//! An in-process Secrets Manager answering `GetSecretValue` over HTTP, so the
//! real AWS SDK client (signing, the JSON protocol, error parsing) runs
//! without Docker or AWS.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const TARGET: &str = "secretsmanager.GetSecretValue";

#[derive(Default)]
struct State {
    secrets: Mutex<BTreeMap<String, String>>,
    requests: AtomicUsize,
    refuse: AtomicBool,
    stall_ms: AtomicU64,
}

/// Serves until the test's runtime ends.
pub(crate) struct StubSecretsManager {
    pub(crate) endpoint: String,
    state: Arc<State>,
}

impl StubSecretsManager {
    pub(crate) async fn start() -> StubSecretsManager {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(State::default());
        let serving = state.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(answer(stream, serving.clone()));
            }
        });
        StubSecretsManager { endpoint, state }
    }

    pub(crate) fn put(&self, id: &str, json: &str) {
        self.state
            .secrets
            .lock()
            .unwrap()
            .insert(id.to_owned(), json.to_owned());
    }

    /// `GetSecretValue` calls answered so far.
    pub(crate) fn requests(&self) -> usize {
        self.state.requests.load(Ordering::SeqCst)
    }

    /// Answer every later call with `AccessDeniedException`.
    pub(crate) fn refuse(&self) {
        self.state.refuse.store(true, Ordering::SeqCst);
    }

    /// Hold every later answer for `stall` first.
    pub(crate) fn stall(&self, stall: Duration) {
        let ms = u64::try_from(stall.as_millis()).unwrap();
        self.state.stall_ms.store(ms, Ordering::SeqCst);
    }

    pub(crate) async fn config(&self) -> aws_types::SdkConfig {
        macro_aws_config::local_aws_config(&self.endpoint).await
    }
}

/// One request per connection: read the head and body, answer, close.
async fn answer(mut stream: TcpStream, state: Arc<State>) {
    let mut request = Vec::new();
    let mut chunk = [0u8; 4096];
    let (head, body_start) = loop {
        let read = stream.read(&mut chunk).await.unwrap();
        assert!(read > 0, "the client closed before sending a request");
        request.extend_from_slice(&chunk[..read]);
        if let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
            break (String::from_utf8(request[..end].to_vec()).unwrap(), end + 4);
        }
    };

    let header = |name: &str| {
        head.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name)
                .then(|| value.trim().to_owned())
        })
    };
    let length: usize = header("content-length").unwrap().parse().unwrap();
    while request.len() < body_start + length {
        let read = stream.read(&mut chunk).await.unwrap();
        request.extend_from_slice(&chunk[..read]);
    }
    assert_eq!(header("x-amz-target").as_deref(), Some(TARGET));
    assert!(
        header("authorization").is_some_and(|a| a.starts_with("AWS4-HMAC-SHA256")),
        "the SDK signs every request"
    );

    let body: serde_json::Value =
        serde_json::from_slice(&request[body_start..body_start + length]).unwrap();
    let id = body["SecretId"].as_str().unwrap().to_owned();
    state.requests.fetch_add(1, Ordering::SeqCst);
    let stall = state.stall_ms.load(Ordering::SeqCst);
    if stall > 0 {
        tokio::time::sleep(Duration::from_millis(stall)).await;
    }

    let stored = state.secrets.lock().unwrap().get(&id).cloned();
    let (status, json) = if state.refuse.load(Ordering::SeqCst) {
        (
            "400 Bad Request",
            serde_json::json!({ "__type": "AccessDeniedException", "message": "denied" }),
        )
    } else if let Some(secret) = stored {
        (
            "200 OK",
            serde_json::json!({
                "ARN": format!("arn:aws:secretsmanager:us-east-1:000000000000:secret:{id}"),
                "Name": id,
                "SecretString": secret,
                "VersionId": "v1",
            }),
        )
    } else {
        (
            "400 Bad Request",
            serde_json::json!({
                "__type": "ResourceNotFoundException",
                "message": "Secrets Manager can't find the specified secret.",
            }),
        )
    };

    let body = json.to_string();
    let response = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/x-amz-json-1.1\r\n\
         content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await.unwrap();
    let _ = stream.shutdown().await;
}

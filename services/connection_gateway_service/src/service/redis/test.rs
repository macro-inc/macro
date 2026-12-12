use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use connection_gateway_models::fanout::{ConnId, GatewayId, ToGateway, outbound_channel};
use futures::StreamExt;
use redis::AsyncCommands;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::{MessageWithConnection, REDIS_CHANNEL, post_message};
use crate::service::fanout::run_outbound_subscription;

/// A throwaway Redis. The shared connection is what `post_message` publishes
/// on; this stands in for that process so the test can restart it.
struct Redis {
    child: Child,
    port: u16,
    dir: std::path::PathBuf,
}

impl Redis {
    fn start() -> Self {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let dir = std::env::temp_dir().join(format!("connection-gateway-redis-{port}"));
        std::fs::create_dir_all(&dir).unwrap();
        let child = spawn(port, &dir);
        Self { child, port, dir }
    }

    fn restart(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // The port is released when the process exits.
        std::thread::sleep(Duration::from_millis(200));
        self.child = spawn(self.port, &self.dir);
    }

    fn url(&self) -> String {
        format!("redis://127.0.0.1:{}", self.port)
    }
}

impl Drop for Redis {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn spawn(port: u16, dir: &std::path::Path) -> Child {
    let mut child = Command::new("redis-server")
        .args([
            "--bind",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "--protected-mode",
            "no",
            "--save",
            "",
            "--appendonly",
            "no",
            "--dir",
            &dir.display().to_string(),
            "--daemonize",
            "no",
            "--loglevel",
            "notice",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("redis-server on PATH");
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let lines = BufReader::new(stdout)
            .lines()
            .chain(BufReader::new(stderr).lines());
        for line in lines.map_while(Result::ok) {
            if line.contains("Ready to accept connections") {
                let _ = ready_tx.send(());
                break;
            }
        }
    });
    ready_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("redis-server started");
    child
}

async fn subscribe(client: &redis::Client) -> (redis::aio::PubSubSink, redis::aio::PubSubStream) {
    let (mut sink, stream) = client
        .get_async_pubsub()
        .await
        .expect("pub/sub connection")
        .split();
    sink.subscribe(REDIS_CHANNEL)
        .await
        .expect("subscribe to the relay channel");
    (sink, stream)
}

fn relayed(data: &str) -> MessageWithConnection {
    MessageWithConnection {
        message: crate::model::message::Message::new("ping".to_string(), data.to_string()),
        connection_id: "connection-1".to_string(),
    }
}

fn frame(bytes: &[u8]) -> Vec<u8> {
    postcard::to_stdvec(&ToGateway::Frame {
        conn: ConnId("connection-1".to_string()),
        text: false,
        payload: bytes.to_vec(),
    })
    .expect("frame encodes")
}

/// Publish until a subscriber has the payload. A publish can succeed with
/// nobody listening, and the command that hits a dead socket still errors
/// while `ConnectionManager` retries the socket.
async fn publish_until_received(
    manager: &mut redis::aio::ConnectionManager,
    channel: &str,
    payload: &[u8],
    received: &mut UnboundedReceiver<Vec<u8>>,
) -> Vec<u8> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        match manager.publish::<_, _, ()>(channel, payload).await {
            Ok(()) => {}
            Err(error) if tokio::time::Instant::now() < deadline => {
                tracing::debug!(error = ?error, "publish while redis reconnects");
            }
            Err(error) => panic!("publish did not recover after redis restarted: {error}"),
        }
        match tokio::time::timeout(Duration::from_millis(200), received.recv()).await {
            Ok(Some(payload)) => return payload,
            Ok(None) => panic!("outbound subscription ended"),
            Err(_) if tokio::time::Instant::now() < deadline => {}
            Err(_) => panic!("outbound frame was not delivered after redis restarted"),
        }
    }
}

/// The relay publish uses one `ConnectionManager`. The outbound fanout
/// subscription is the loop `poll_outbound` runs. Both deliver again after
/// Redis restarts, without building a new manager or a new gateway process.
#[tokio::test]
#[ignore = "needs redis-server on PATH"]
async fn publish_works_again_after_redis_restarts() {
    let mut server = Redis::start();
    let client = redis::Client::open(server.url()).unwrap();
    let mut manager = client
        .get_connection_manager()
        .await
        .expect("connection manager");

    let outbound = outbound_channel(&GatewayId("gateway-1".to_string()));
    let (outbound_tx, mut outbound_rx) = unbounded_channel();
    let fanout = tokio::spawn(run_outbound_subscription(
        Arc::new(client.clone()),
        outbound.clone(),
        move |payload| {
            let outbound_tx = outbound_tx.clone();
            async move {
                let _ = outbound_tx.send(payload);
            }
        },
    ));

    let (_sink, mut stream) = subscribe(&client).await;
    post_message(manager.clone(), relayed("before"))
        .await
        .unwrap();
    let first = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("the first publish is delivered")
        .expect("subscription stayed open");
    let first: MessageWithConnection = first.get_payload().unwrap();
    assert_eq!(first.message.data, "before");

    let before = frame(b"frame-before");
    let delivered =
        publish_until_received(&mut manager, &outbound, &before, &mut outbound_rx).await;
    let decoded: ToGateway = postcard::from_bytes(&delivered).unwrap();
    match decoded {
        ToGateway::Frame { payload, .. } => assert_eq!(payload, b"frame-before"),
        other => panic!("expected a binary frame, got {other:?}"),
    }

    server.restart();

    let client = redis::Client::open(server.url()).unwrap();
    let (_sink, mut stream) = subscribe(&client).await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        match post_message(manager.clone(), relayed("after")).await {
            Ok(()) => break,
            Err(error) if tokio::time::Instant::now() < deadline => {
                tracing::debug!(error = ?error, "publish while redis reconnects");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Err(error) => panic!("publish did not recover after redis restarted: {error}"),
        }
    }
    let second = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("the publish after restart is delivered")
        .expect("resubscribed stream stayed open");
    let second: MessageWithConnection = second.get_payload().unwrap();
    assert_eq!(second.message.data, "after");

    let after = frame(b"frame-after");
    let delivered = publish_until_received(&mut manager, &outbound, &after, &mut outbound_rx).await;
    let decoded: ToGateway = postcard::from_bytes(&delivered).unwrap();
    match decoded {
        ToGateway::Frame { payload, .. } => assert_eq!(payload, b"frame-after"),
        other => panic!("expected a binary frame after restart, got {other:?}"),
    }
    fanout.abort();
}

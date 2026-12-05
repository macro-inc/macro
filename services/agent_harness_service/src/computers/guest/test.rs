//! The guest routes end to end over a real socket, on a store fake.

use std::time::Duration;

use futures::{SinkExt as _, StreamExt as _};
use hosted_runtimes::domain::enrollment::EnrollmentGeneration;
use hosted_runtimes::domain::guest::{
    ClaimVerdict, GuestClaim, GuestCredentialId, GuestIdentity, GuestStore,
};
use teammate_guest_protocol::command::Capability;
use teammate_guest_protocol::frame::{Build, HomeStatus, PROTOCOL_VERSION};
use tokio_tungstenite::tungstenite;
use uuid::Uuid;

use super::*;

const COMPUTER: ComputerId =
    ComputerId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0c01));

#[derive(Debug, thiserror::Error)]
#[error("fake guest store failure")]
struct FakeError;

/// One live credential, a scripted claim verdict, and the presence rows.
struct FakeGuests {
    credential: GuestCredential,
    identity: GuestIdentity,
    verdict: ClaimVerdict,
    revoked: Arc<Mutex<bool>>,
    connections: Mutex<HashMap<ComputerId, GuestConnectionId>>,
}

impl GuestStore for FakeGuests {
    type Err = FakeError;

    async fn claim(&self, _claim: GuestClaim) -> Result<ClaimVerdict, FakeError> {
        Ok(self.verdict)
    }

    async fn authenticate(&self, hash: [u8; 32]) -> Result<Option<GuestIdentity>, FakeError> {
        let live = hash == self.credential.hash() && !*self.revoked.lock().unwrap();
        Ok(live.then_some(self.identity))
    }

    async fn revoked(
        &self,
        credentials: Vec<GuestCredentialId>,
    ) -> Result<Vec<GuestCredentialId>, FakeError> {
        if *self.revoked.lock().unwrap() {
            Ok(credentials)
        } else {
            Ok(Vec::new())
        }
    }

    async fn connected(&self, connection: GuestConnection) -> Result<(), FakeError> {
        self.connections
            .lock()
            .unwrap()
            .insert(connection.identity.computer_id, connection.id);
        Ok(())
    }

    async fn renew(
        &self,
        _replica: HarnessReplica,
        live: Vec<(ComputerId, GuestConnectionId)>,
    ) -> Result<Vec<GuestConnectionId>, FakeError> {
        let connections = self.connections.lock().unwrap();
        Ok(live
            .into_iter()
            .filter(|(computer, connection)| connections.get(computer) == Some(connection))
            .map(|(_, connection)| connection)
            .collect())
    }

    async fn disconnected(
        &self,
        computer_id: ComputerId,
        connection: GuestConnectionId,
    ) -> Result<(), FakeError> {
        let mut connections = self.connections.lock().unwrap();
        if connections.get(&computer_id) == Some(&connection) {
            connections.remove(&computer_id);
        }
        Ok(())
    }
}

struct Served {
    base: String,
    credential: String,
    routes: GuestRoutes<FakeGuests>,
    revoked: Arc<Mutex<bool>>,
}

async fn serve(verdict: ClaimVerdict) -> Served {
    let credential = GuestCredential::generate();
    let raw = credential.expose().to_owned();
    let revoked = Arc::new(Mutex::new(false));
    let routes = GuestRoutes {
        guests: Arc::new(GuestService::new(FakeGuests {
            credential,
            identity: GuestIdentity {
                credential: GuestCredentialId::generate(),
                computer_id: COMPUTER,
                generation: EnrollmentGeneration::new(1),
            },
            verdict,
            revoked: Arc::clone(&revoked),
            connections: Mutex::new(HashMap::new()),
        })),
        sockets: Arc::new(GuestSockets::new(HarnessReplica::from_uuid(
            Uuid::from_u128(7),
        ))),
        claims: Arc::new(DialBudget::new(
            std::num::NonZeroU32::new(2).unwrap(),
            Duration::from_secs(60),
        )),
        dials: Arc::default(),
        timings: GuestTimings {
            hello_deadline: Duration::from_millis(300),
            heartbeat: Duration::from_millis(100),
            silence: Duration::from_secs(30),
        },
    };
    let app = router(routes.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });
    Served {
        base: format!("127.0.0.1:{}", address.port()),
        credential: raw,
        routes,
        revoked,
    }
}

type Client =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn dial_request(base: &str, bearer: Option<&str>) -> tungstenite::handshake::client::Request {
    use tungstenite::client::IntoClientRequest as _;
    let mut request = format!("ws://{base}/computers/guest/ws")
        .into_client_request()
        .unwrap();
    if let Some(bearer) = bearer {
        request
            .headers_mut()
            .insert("authorization", format!("Bearer {bearer}").parse().unwrap());
    }
    request
}

async fn dial(served: &Served) -> Client {
    tokio_tungstenite::connect_async(dial_request(&served.base, Some(&served.credential)))
        .await
        .unwrap()
        .0
}

fn hello_frame(protocol: u16, generation: u64) -> tungstenite::Message {
    let frame = GuestFrame::Hello {
        hello: Hello {
            protocol,
            build: Build {
                version: "0.1.0".to_owned(),
                commit: "abc123".to_owned(),
            },
            capabilities: vec![Capability::AgentDeliver],
            image: None,
            generation,
            runtime: None,
            home: HomeStatus::Active,
        },
    };
    tungstenite::Message::text(serde_json::to_string(&frame).unwrap())
}

/// Read until the harness closes; the close code it sent.
async fn closed_with(client: &mut Client) -> u16 {
    loop {
        match client.next().await {
            Some(Ok(tungstenite::Message::Close(Some(frame)))) => return frame.code.into(),
            Some(Ok(tungstenite::Message::Close(None))) | None | Some(Err(_)) => {
                panic!("closed without a code")
            }
            Some(Ok(_)) => {}
        }
    }
}

/// Read until the harness pings.
async fn pinged(client: &mut Client) {
    loop {
        match client.next().await {
            Some(Ok(tungstenite::Message::Ping(_))) => return,
            Some(Ok(_)) => {}
            other => panic!("expected a ping, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_dial_without_a_live_credential_is_refused_before_the_upgrade() {
    let served = serve(ClaimVerdict::Granted).await;
    let other = GuestCredential::generate();
    for bearer in [None, Some("mhns_not_a_guest"), Some(other.expose())] {
        match tokio_tungstenite::connect_async(dial_request(&served.base, bearer)).await {
            Err(tungstenite::Error::Http(response)) => {
                assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn a_guest_that_says_hello_is_pinged_and_replaced_by_its_next_socket() {
    let spans = crate::test_spans::exported_spans();
    let served = serve(ClaimVerdict::Granted).await;
    let mut first = dial(&served).await;
    first.send(hello_frame(PROTOCOL_VERSION, 1)).await.unwrap();
    pinged(&mut first).await;

    // The connect span ended with the admission, before the first ping.
    let connected = spans
        .exporter
        .get_finished_spans()
        .unwrap()
        .into_iter()
        .filter(|span| span.name == "teammates.guest.connect")
        .map(|span| {
            span.attributes
                .iter()
                .map(|attribute| (attribute.key.to_string(), attribute.value.to_string()))
                .collect::<HashMap<_, _>>()
        })
        .find(|attributes| {
            attributes.get("outcome").map(String::as_str) == Some("connected")
                && attributes.get("computer_id") == Some(&COMPUTER.to_string())
        })
        .expect("a connect span for the admitted socket");
    assert_eq!(connected["protocol"], PROTOCOL_VERSION.to_string());
    assert_eq!(connected["build.commit"], "abc123");
    assert_eq!(connected["capability_count"], "1");

    let recorded = served.routes.sockets.live();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].identity.computer_id, COMPUTER);

    let mut second = dial(&served).await;
    second.send(hello_frame(PROTOCOL_VERSION, 1)).await.unwrap();
    assert_eq!(closed_with(&mut first).await, 4409);
    pinged(&mut second).await;
    let live = served.routes.sockets.live();
    assert_eq!(live.len(), 1);
    assert_ne!(live[0].connection, recorded[0].connection);
}

#[tokio::test]
async fn a_socket_whose_credential_is_revoked_is_closed_at_the_next_renewal() {
    let served = serve(ClaimVerdict::Granted).await;
    let mut client = dial(&served).await;
    client.send(hello_frame(PROTOCOL_VERSION, 1)).await.unwrap();
    pinged(&mut client).await;

    // Still held and recorded: a renewal closes nothing.
    renew(&served.routes.guests, &served.routes.sockets).await;
    assert_eq!(served.routes.sockets.live().len(), 1);

    *served.revoked.lock().unwrap() = true;
    renew(&served.routes.guests, &served.routes.sockets).await;
    assert_eq!(closed_with(&mut client).await, 4401);
    assert!(served.routes.sockets.live().is_empty());
}

#[tokio::test]
async fn a_hello_naming_another_generation_than_the_credentials_is_closed_as_revoked() {
    let served = serve(ClaimVerdict::Granted).await;
    let mut client = dial(&served).await;
    client.send(hello_frame(PROTOCOL_VERSION, 2)).await.unwrap();
    assert_eq!(closed_with(&mut client).await, 4401);
    assert!(served.routes.sockets.live().is_empty());
}

#[tokio::test]
async fn a_socket_without_this_protocols_hello_is_closed() {
    let served = serve(ClaimVerdict::Granted).await;

    let mut other_protocol = dial(&served).await;
    other_protocol
        .send(hello_frame(PROTOCOL_VERSION + 1, 1))
        .await
        .unwrap();
    assert_eq!(closed_with(&mut other_protocol).await, 4400);

    let mut not_hello = dial(&served).await;
    not_hello
        .send(tungstenite::Message::text(
            r#"{"frame":"event","event":{"event":"home","status":"active"}}"#,
        ))
        .await
        .unwrap();
    assert_eq!(closed_with(&mut not_hello).await, 4400);

    let mut silent = dial(&served).await;
    assert_eq!(closed_with(&mut silent).await, 4408);
    assert!(served.routes.sockets.live().is_empty());
}

#[tokio::test]
async fn claims_answer_by_verdict_within_the_computers_budget() {
    let client = reqwest::Client::new();
    let body = serde_json::json!({ "generation": 1, "secret": "ab".repeat(32) });
    for (verdict, status) in [
        (ClaimVerdict::WrongSecret, StatusCode::UNAUTHORIZED),
        (ClaimVerdict::Superseded, StatusCode::GONE),
        (ClaimVerdict::Busy, StatusCode::SERVICE_UNAVAILABLE),
    ] {
        let served = serve(verdict).await;
        let response = client
            .post(format!(
                "http://{}/computers/{COMPUTER}/guest/claim",
                served.base
            ))
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status.as_u16());
        if verdict == ClaimVerdict::Busy {
            assert_eq!(response.headers()["retry-after"], "2");
        }
    }

    let served = serve(ClaimVerdict::Granted).await;
    let url = format!("http://{}/computers/{COMPUTER}/guest/claim", served.base);
    let granted: serde_json::Value = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let credential = granted["credential"].as_str().unwrap();
    assert!(GuestCredential::parse(credential).is_ok());

    client.post(&url).json(&body).send().await.unwrap();
    let limited = client.post(&url).json(&body).send().await.unwrap();
    assert_eq!(limited.status().as_u16(), 429);
    assert!(limited.headers().contains_key("retry-after"));
}

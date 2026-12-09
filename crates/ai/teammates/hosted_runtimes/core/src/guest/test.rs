use std::collections::HashMap;
use std::sync::Mutex;

use uuid::Uuid;

use super::*;

const COMPUTER: ComputerId =
    ComputerId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0c01));

#[derive(Debug, thiserror::Error)]
#[error("fake guest store failure")]
struct FakeError;

struct FakeCredential {
    id: GuestCredentialId,
    computer_id: ComputerId,
    generation: EnrollmentGeneration,
    hash: [u8; 32],
    revoked: bool,
}

/// The store as the Postgres adapter behaves, in memory.
#[derive(Default)]
struct FakeGuests {
    generations: Mutex<HashMap<ComputerId, EnrollmentGeneration>>,
    claims: Mutex<HashMap<(ComputerId, EnrollmentGeneration), [u8; 32]>>,
    credentials: Mutex<Vec<FakeCredential>>,
    connections: Mutex<HashMap<ComputerId, GuestConnectionId>>,
}

impl FakeGuests {
    fn issue(&self, generation: u32, secret: &GuestSecret) {
        let generation = EnrollmentGeneration::new(generation);
        self.generations
            .lock()
            .unwrap()
            .insert(COMPUTER, generation);
        self.claims
            .lock()
            .unwrap()
            .insert((COMPUTER, generation), secret.hash());
    }
}

impl GuestStore for FakeGuests {
    type Err = FakeError;

    async fn claim(&self, claim: GuestClaim) -> Result<ClaimVerdict, FakeError> {
        let claims = self.claims.lock().unwrap();
        let facts = ClaimFacts {
            current: self
                .generations
                .lock()
                .unwrap()
                .get(&claim.computer_id)
                .copied(),
            issued: claims.get(&(claim.computer_id, claim.generation)).cloned(),
        };
        let verdict = judge_claim(&facts, claim.generation, &claim.secret_hash);
        if verdict == ClaimVerdict::Granted {
            let mut credentials = self.credentials.lock().unwrap();
            for credential in credentials.iter_mut() {
                if credential.computer_id == claim.computer_id
                    && credential.generation <= claim.generation
                {
                    credential.revoked = true;
                }
            }
            credentials.push(FakeCredential {
                id: claim.credential.id,
                computer_id: claim.computer_id,
                generation: claim.generation,
                hash: claim.credential.hash,
                revoked: false,
            });
        }
        Ok(verdict)
    }

    async fn authenticate(&self, hash: [u8; 32]) -> Result<Option<GuestIdentity>, FakeError> {
        Ok(self
            .credentials
            .lock()
            .unwrap()
            .iter()
            .find(|credential| credential.hash == hash && !credential.revoked)
            .map(|credential| GuestIdentity {
                credential: credential.id,
                computer_id: credential.computer_id,
                generation: credential.generation,
            }))
    }

    async fn revoked(
        &self,
        credentials: Vec<GuestCredentialId>,
    ) -> Result<Vec<GuestCredentialId>, FakeError> {
        Ok(self
            .credentials
            .lock()
            .unwrap()
            .iter()
            .filter(|credential| credential.revoked && credentials.contains(&credential.id))
            .map(|credential| credential.id)
            .collect())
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
    ) -> Result<bool, FakeError> {
        let mut connections = self.connections.lock().unwrap();
        let current = connections.get(&computer_id) == Some(&connection);
        if current {
            connections.remove(&computer_id);
        }
        Ok(current)
    }
}

#[tokio::test]
async fn a_claim_with_the_right_secret_grants_a_credential_and_a_reclaim_replaces_it() {
    let secret = GuestSecret::generate();
    let service = GuestService::new(FakeGuests::default());
    service.store.issue(1, &secret);

    let credential = service.claim(COMPUTER, 1, &secret).await.unwrap();
    assert!(GuestCredential::parse(credential.expose()).is_ok());
    let identity = service.authenticate(&credential).await.unwrap().unwrap();
    assert_eq!(identity.computer_id, COMPUTER);
    assert_eq!(identity.generation, EnrollmentGeneration::new(1));

    // A guest that crashed before keeping it claims again: the new
    // credential works and the first is revoked.
    let again = service.claim(COMPUTER, 1, &secret).await.unwrap();
    assert_ne!(again.expose(), credential.expose());
    assert_eq!(service.authenticate(&credential).await.unwrap(), None);
    assert_eq!(
        service
            .authenticate(&again)
            .await
            .unwrap()
            .unwrap()
            .computer_id,
        COMPUTER
    );
}

#[tokio::test]
async fn a_claim_with_another_secret_is_refused() {
    let secret = GuestSecret::generate();
    let service = GuestService::new(FakeGuests::default());
    service.store.issue(1, &secret);
    service.claim(COMPUTER, 1, &secret).await.unwrap();

    let wrong = service.claim(COMPUTER, 1, &GuestSecret::generate()).await;
    assert!(matches!(wrong, Err(GuestClaimError::WrongSecret)));
    let unknown_computer = service
        .claim(ComputerId::new_from_uuid(Uuid::from_u128(9)), 1, &secret)
        .await;
    assert!(matches!(
        unknown_computer,
        Err(GuestClaimError::WrongSecret)
    ));
    let future_generation = service.claim(COMPUTER, 2, &secret).await;
    assert!(matches!(
        future_generation,
        Err(GuestClaimError::WrongSecret)
    ));
    let beyond_u32 = service.claim(COMPUTER, u64::MAX, &secret).await;
    assert!(matches!(beyond_u32, Err(GuestClaimError::WrongSecret)));
}

#[tokio::test]
async fn a_newer_generation_supersedes_and_revokes_the_older() {
    let first = GuestSecret::generate();
    let second = GuestSecret::generate();
    let service = GuestService::new(FakeGuests::default());
    service.store.issue(1, &first);
    let old = service.claim(COMPUTER, 1, &first).await.unwrap();
    let old_identity = service.authenticate(&old).await.unwrap().unwrap();

    service.store.issue(2, &second);
    let stale = service.claim(COMPUTER, 1, &first).await;
    assert!(matches!(stale, Err(GuestClaimError::Superseded)));

    let new = service.claim(COMPUTER, 2, &second).await.unwrap();
    assert_eq!(service.authenticate(&old).await.unwrap(), None);
    assert_eq!(
        service
            .authenticate(&new)
            .await
            .unwrap()
            .unwrap()
            .generation,
        EnrollmentGeneration::new(2)
    );

    // A socket still open on the old credential is told to close as revoked.
    let socket = GuestConnectionId::generate();
    let replica = HarnessReplica::from_uuid(Uuid::from_u128(7));
    let hello = teammate_guest_protocol::frame::Hello {
        protocol: PROTOCOL_VERSION,
        build: teammate_guest_protocol::frame::Build {
            version: "0.1.0".to_owned(),
            commit: "abc".to_owned(),
        },
        capabilities: teammate_guest_protocol::command::Capabilities::default(),
        image: None,
        generation: 1,
        runtime: None,
        home: teammate_guest_protocol::frame::HomeStatus::Active,
    };
    service
        .connected(GuestConnection {
            id: socket,
            identity: old_identity,
            replica,
            hello,
        })
        .await
        .unwrap();
    let renewal = service
        .renew(
            replica,
            &[LiveGuest {
                connection: socket,
                identity: old_identity,
            }],
        )
        .await
        .unwrap();
    assert_eq!(
        renewal,
        Renewal {
            revoked: vec![socket],
            replaced: Vec::new(),
        }
    );
}

#[tokio::test]
async fn renewal_names_a_socket_another_replaced() {
    let secret = GuestSecret::generate();
    let service = GuestService::new(FakeGuests::default());
    service.store.issue(1, &secret);
    let credential = service.claim(COMPUTER, 1, &secret).await.unwrap();
    let identity = service.authenticate(&credential).await.unwrap().unwrap();
    let older = GuestConnectionId::generate();
    let newer = GuestConnectionId::generate();
    service
        .store
        .connections
        .lock()
        .unwrap()
        .insert(COMPUTER, newer);

    let renewal = service
        .renew(
            HarnessReplica::from_uuid(Uuid::from_u128(7)),
            &[
                LiveGuest {
                    connection: older,
                    identity,
                },
                LiveGuest {
                    connection: newer,
                    identity,
                },
            ],
        )
        .await
        .unwrap();
    assert_eq!(
        renewal,
        Renewal {
            revoked: Vec::new(),
            replaced: vec![older],
        }
    );
}

#[test]
fn credentials_have_one_shape() {
    let credential = GuestCredential::generate();
    let raw = credential.expose();
    assert_eq!(raw.len(), 4 + 12 + 1 + 64);
    assert_eq!(credential.prefix(), &raw[..16]);
    assert!(raw[4..16] == raw[17..29]);
    assert!(GuestCredential::parse(raw).is_ok());

    for refused in [
        "",
        "mgc_",
        "mhns_0123456789ab_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "mgc_0123456789AB_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "mgc_0123456789ab_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde",
        "mgc_0123456789ab_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0",
    ] {
        assert!(GuestCredential::parse(refused).is_err(), "{refused}");
    }
    assert_eq!(format!("{credential:?}"), "GuestCredential(**redacted**)");
}

#[test]
fn a_guest_secret_travels_in_an_agents_enrollment_and_only_there() {
    let secret = GuestSecret::generate();
    let raw = secret.expose().to_owned();
    assert!(is_lower_hex(&raw, 64));
    let mut enrollment = crate::fakes::enrollment(COMPUTER, true);
    enrollment.claim = crate::enrollment::EnrollmentClaim::Agent {
        guest_secret: secret,
    };

    let json = serde_json::to_value(&enrollment).unwrap();
    assert_eq!(json["role"], "agent");
    assert_eq!(json["guest_secret"], serde_json::json!(raw));
    assert!(json.get("pairing_id").is_none());
    assert!(json.get("device_secret").is_none());
    let read: crate::enrollment::Enrollment = serde_json::from_value(json).unwrap();
    assert_eq!(read, enrollment);
    assert_eq!(read.pairing_id(), None);
    assert!(!format!("{enrollment:?}").contains(&raw));

    // A person's enrollment carries its pairing, as macrod reads it, and no
    // guest secret.
    let person = crate::fakes::enrollment(COMPUTER, false);
    let json = serde_json::to_value(&person).unwrap();
    assert_eq!(json["role"], "person");
    assert_eq!(json["device_secret"], "fixture-pairing-value");
    assert!(json.get("guest_secret").is_none());
    let read: crate::enrollment::Enrollment = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(read, person);

    // An agent's enrollment without its secret is not one.
    let mut agent = serde_json::to_value(&enrollment).unwrap();
    agent.as_object_mut().unwrap().remove("guest_secret");
    assert!(serde_json::from_value::<crate::enrollment::Enrollment>(agent).is_err());
    assert!(serde_json::from_value::<GuestSecret>(serde_json::json!("not hex")).is_err());
}

#[test]
fn only_this_protocol_and_the_credentials_generation_are_admitted() {
    let identity = GuestIdentity {
        credential: GuestCredentialId::generate(),
        computer_id: COMPUTER,
        generation: EnrollmentGeneration::new(1),
    };
    let mut hello = teammate_guest_protocol::frame::Hello {
        protocol: PROTOCOL_VERSION,
        build: teammate_guest_protocol::frame::Build {
            version: "0.1.0".to_owned(),
            commit: "abc".to_owned(),
        },
        capabilities: teammate_guest_protocol::command::Capabilities::default(),
        image: None,
        generation: 1,
        runtime: None,
        home: teammate_guest_protocol::frame::HomeStatus::Active,
    };
    assert_eq!(admit_hello(&hello, &identity), Ok(()));
    hello.generation = 2;
    assert_eq!(admit_hello(&hello, &identity), Err(GuestClose::Revoked));
    hello.generation = 1;
    hello.protocol = PROTOCOL_VERSION + 1;
    assert_eq!(admit_hello(&hello, &identity), Err(GuestClose::Protocol));
}

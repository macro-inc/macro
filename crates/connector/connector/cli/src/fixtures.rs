//! Test fixtures: Connect rows sealed exactly as Connect sealed them (KMS data
//! key under `{customer_id, connection_id}`, AES-256-GCM with
//! `connect-grant-v1:{customer}:{connection}` as associated data), an
//! in-memory `OldStore`, and a `ClientRegistry` that can hold non-current
//! clients.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use connector_core::model::{ClientId, OAuthClient, Result};
use connector_core::ports::outbound::ClientRegistry;
use connector_testkit::adapters::{FakeVault, MemConnectionRepo, MemSecrets};
use macro_kms::{EncryptionContext, FakeKms, Kms, KmsKeyId, Plaintext, Purpose, SchemeVersion};
use serde_json::json;
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

use crate::clients::ClientImport;
use crate::migrate::Ports;
use crate::old::{OldConnection, OldDcrClient, OldEnvelope, OldGrant, OldStore, SourceError};

/// The key ARN Connect's rows record.
pub const OLD_KEY: &str = "arn:aws:kms:us-east-1:111111111111:key/connect-grants";
/// Macro's customer in the fixtures.
pub const MACRO: Uuid = Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_00aa);
/// Another customer.
pub const OTHER_CUSTOMER: Uuid = Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_00bb);

/// A deterministic UUID for fixture `n`.
pub fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0000 + n)
}

/// Bytes derived from `seed`, standing in for randomness.
fn bytes<const N: usize>(seed: &str) -> [u8; N] {
    let digest = Sha256::digest(seed.as_bytes());
    let mut out = [0_u8; N];
    out.copy_from_slice(&digest[..N]);
    out
}

/// Seals `plaintext` as Connect's `KmsKeyWrapper` + `EnvelopeCipher::seal`
/// did, bound to (`customer`, `connection`), with the AAD spelled out here.
pub async fn seal_old(
    kms: &FakeKms,
    customer: Uuid,
    connection: Uuid,
    plaintext: &[u8],
) -> OldEnvelope {
    let aad = format!("connect-grant-v1:{customer}:{connection}");
    seal_old_with_aad(kms, customer, connection, &aad, plaintext).await
}

/// [`seal_old`] with the KMS context of (`customer`, `connection`) but any
/// associated data.
pub async fn seal_old_with_aad(
    kms: &FakeKms,
    customer: Uuid,
    connection: Uuid,
    aad: &str,
    plaintext: &[u8],
) -> OldEnvelope {
    let data_key: [u8; 32] = bytes(&format!("data-key/{connection}"));
    let context = EncryptionContext::unmigrated(
        Purpose::new("connect-fixture"),
        SchemeVersion::new(1),
        HashMap::from([
            ("customer_id".to_owned(), customer.to_string()),
            ("connection_id".to_owned(), connection.to_string()),
        ]),
        None,
    )
    .expect("context");
    let key = KmsKeyId::new(OLD_KEY.to_owned()).expect("key");
    let (wrapped, arn) = kms
        .encrypt(&key, &context, &Plaintext::new(data_key.to_vec()))
        .await
        .expect("fake kms encrypt");
    let nonce: [u8; 12] = bytes(&format!("nonce/{connection}"));
    let ciphertext = Aes256Gcm::new(&data_key.into())
        .encrypt(
            (&nonce).into(),
            Payload {
                msg: plaintext,
                aad: aad.as_bytes(),
            },
        )
        .expect("aes-gcm");
    OldEnvelope {
        ciphertext,
        nonce: nonce.to_vec(),
        encrypted_data_key: wrapped,
        kms_key_id: arn.as_str().to_owned(),
        encryption_version: 1,
    }
}

/// Connect's `GrantData` JSON.
pub fn grant_json(
    access: &str,
    refresh: Option<&str>,
    token_type: &str,
    expires_at: Option<DateTime<Utc>>,
    scopes: &[&str],
) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "access_token": access,
        "refresh_token": refresh,
        "token_type": token_type,
        "expires_at": expires_at,
        "scopes": scopes,
    }))
    .expect("json")
}

/// A connection row of Macro's for `user@example.com`, without a grant yet.
pub fn row(n: u128, user: &str, app_id: &str) -> OldConnection {
    OldConnection {
        id: id(n),
        customer_id: MACRO,
        external_user_id: format!("macro|{user}@example.com"),
        app_id: app_id.to_owned(),
        status: "active".to_owned(),
        scopes: vec!["read".to_owned()],
        oauth_issuer: None,
        oauth_client_id: None,
        oauth_registration_kind: None,
        vendor_account: Some(format!("{:x}", Sha256::digest(format!("vendor/{n}")))),
        tenant: None,
        tenant_mcp_url: None,
        grant: None,
    }
}

/// `row` with its client fields set.
pub fn with_client(
    mut row: OldConnection,
    kind: &str,
    issuer: &str,
    client: &str,
) -> OldConnection {
    row.oauth_registration_kind = Some(kind.to_owned());
    row.oauth_issuer = Some(issuer.to_owned());
    row.oauth_client_id = Some(client.to_owned());
    row
}

/// Seals `plaintext` for `row` and attaches it as its grant.
pub async fn with_grant(
    kms: &FakeKms,
    mut row: OldConnection,
    plaintext: &[u8],
    refresh_by: Option<DateTime<Utc>>,
) -> OldConnection {
    let envelope = seal_old(kms, row.customer_id, row.id, plaintext).await;
    row.grant = Some(OldGrant {
        envelope,
        access_token_expires_at: None,
        refresh_by,
    });
    row
}

/// A DCR registration as Connect stored it, its secret sealed with the
/// client binding (nil customer, `SHA-256("{issuer}\0{redirect_uri}")[..16]`).
pub async fn dcr_client(
    kms: &FakeKms,
    issuer: &str,
    redirect_uri: &str,
    client_id: &str,
    secret: Option<&str>,
    replaced: bool,
) -> OldDcrClient {
    let binding: [u8; 16] = bytes(&format!("{issuer}\0{redirect_uri}"));
    let secret = match secret {
        Some(s) => Some(
            seal_old(
                kms,
                Uuid::nil(),
                Uuid::from_bytes(binding),
                &grant_json(s, None, "client_secret", None, &[]),
            )
            .await,
        ),
        None => None,
    };
    OldDcrClient {
        issuer: issuer.to_owned(),
        redirect_uri: redirect_uri.to_owned(),
        client_id: client_id.to_owned(),
        replaced,
        secret,
    }
}

/// Connect's rows in memory.
#[derive(Default)]
pub struct MemOldStore {
    pub connections: Vec<OldConnection>,
    pub dcr: Vec<OldDcrClient>,
}

#[async_trait]
impl OldStore for MemOldStore {
    async fn connections(
        &self,
        customer: Uuid,
    ) -> std::result::Result<Vec<OldConnection>, SourceError> {
        Ok(self
            .connections
            .iter()
            .filter(|c| c.customer_id == customer)
            .cloned()
            .collect())
    }

    async fn dcr_clients(&self) -> std::result::Result<Vec<OldDcrClient>, SourceError> {
        Ok(self.dcr.clone())
    }
}

/// A `ClientRegistry` that, unlike the testkit's, can hold a client that
/// isn't current: (client, current) per issuer.
#[derive(Default)]
pub struct TestRegistry {
    by_issuer: Mutex<BTreeMap<Url, Vec<(OAuthClient, bool)>>>,
}

impl TestRegistry {
    /// Every client at `issuer` with whether it is current.
    pub fn all(&self, issuer: &Url) -> Vec<(OAuthClient, bool)> {
        self.lock().get(issuer).cloned().unwrap_or_default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<Url, Vec<(OAuthClient, bool)>>> {
        self.by_issuer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl ClientRegistry for TestRegistry {
    async fn current(&self, issuer: &Url) -> Result<Option<OAuthClient>> {
        Ok(self
            .lock()
            .get(issuer)
            .and_then(|cs| cs.iter().find(|(_, cur)| *cur).map(|(c, _)| c.clone())))
    }

    async fn get(&self, issuer: &Url, id: &ClientId) -> Result<Option<OAuthClient>> {
        Ok(self
            .lock()
            .get(issuer)
            .and_then(|cs| cs.iter().find(|(c, _)| &c.id == id).map(|(c, _)| c.clone())))
    }

    async fn put_if_absent(&self, issuer: &Url, client: OAuthClient) -> Result<OAuthClient> {
        let mut map = self.lock();
        let clients = map.entry(issuer.clone()).or_default();
        if let Some((c, _)) = clients.iter().find(|(_, cur)| *cur) {
            return Ok(c.clone());
        }
        clients.push((client.clone(), true));
        Ok(client)
    }
}

#[async_trait]
impl ClientImport for TestRegistry {
    async fn add(&self, issuer: &Url, client: OAuthClient, current: bool) -> Result<()> {
        let mut map = self.lock();
        let clients = map.entry(issuer.clone()).or_default();
        if current {
            for (_, cur) in clients.iter_mut() {
                *cur = false;
            }
        }
        clients.retain(|(c, _)| c.id != client.id);
        clients.push((client, current));
        Ok(())
    }
}

/// The new store in memory, kept for inspection.
pub struct Store {
    pub connections: Arc<MemConnectionRepo>,
    pub vault: Arc<FakeVault>,
    pub secrets: Arc<MemSecrets>,
    pub clients: Arc<TestRegistry>,
}

impl Store {
    pub fn new() -> Store {
        Store {
            connections: Arc::new(MemConnectionRepo::new()),
            vault: Arc::new(FakeVault::new(7)),
            secrets: Arc::new(MemSecrets::new()),
            clients: Arc::new(TestRegistry::default()),
        }
    }

    pub fn ports(&self) -> Ports {
        Ports {
            vault: self.vault.clone(),
            connections: self.connections.clone(),
            secrets: self.secrets.clone(),
            clients: self.clients.clone(),
            client_import: self.clients.clone(),
        }
    }
}

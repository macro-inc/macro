//! Minting connector tokens: [`SigningConnectorTokens`] signs them with a
//! [`connector_token::Signer`] and caches each subject's token until a
//! minute before it expires.
//!
//! The signer is a local P-256 key from a PKCS#8 PEM ([`PemSigner`]) in
//! local runs and tests. Hosted environments sign with a KMS key (phase 3):
//! [`kms::KmsSigner`] is its placeholder and refuses to sign until then.

use connector_token::{Claims, Issue, MAX_LIFETIME_SECS, PemSigner, Signer, mint};
use connectors_core::tokens::{ConnectorToken, ConnectorTokens, TokenSubject};
use macro_env::Environment;
use rootcause::Report;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::field::Empty;

#[cfg(test)]
mod test;

/// How long a minted token lives: the longest the service accepts.
pub(crate) const TOKEN_LIFETIME_SECS: u64 = MAX_LIFETIME_SECS;

/// A cached token is minted again once it has less than this left, so a
/// call never sets out with a token about to expire. Short, because the
/// token itself is short: a five-minute margin would re-mint every call.
pub(crate) const REMINT_MARGIN_SECS: u64 = 60;

/// Past this many cached subjects, expired entries are swept on the next
/// mint.
const SWEEP_ABOVE: usize = 10_000;

/// The audience a connector token is for in `environment`: one connector
/// deployment, so a dev token never verifies in prod.
pub fn connector_token_audience(environment: Environment) -> &'static str {
    match environment {
        Environment::Local => "connector-service-local",
        Environment::Develop => "connector-service-dev",
        Environment::Production => "connector-service-prod",
    }
}

/// Seconds since the Unix epoch.
pub(crate) trait Clock: Send + Sync + 'static {
    /// Now.
    fn now(&self) -> u64;
}

/// The system clock.
pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    }
}

#[derive(Clone)]
struct Cached {
    token: ConnectorToken,
    expires_at: u64,
}

/// Connector tokens signed by `S`, cached per subject.
pub(crate) struct SigningConnectorTokens<S> {
    signer: S,
    issuer: String,
    audience: String,
    clock: Arc<dyn Clock>,
    cache: Mutex<HashMap<TokenSubject, Cached>>,
}

impl<S: Signer> SigningConnectorTokens<S> {
    /// Tokens from `issuer` for `audience`, signed by `signer`.
    pub(crate) fn new(
        signer: S,
        issuer: impl Into<String>,
        audience: impl Into<String>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            signer,
            issuer: issuer.into(),
            audience: audience.into(),
            clock,
            cache: Mutex::new(HashMap::new()),
        }
    }

    fn cached(&self, subject: &TokenSubject, now: u64) -> Option<ConnectorToken> {
        let cache = self
            .cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache
            .get(subject)
            .filter(|cached| now.saturating_add(REMINT_MARGIN_SECS) < cached.expires_at)
            .map(|cached| cached.token.clone())
    }

    fn store(&self, subject: &TokenSubject, cached: Cached, now: u64) {
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if cache.len() >= SWEEP_ABOVE {
            cache.retain(|_, held| now < held.expires_at);
        }
        cache.insert(subject.clone(), cached);
    }

    async fn mint(&self, subject: &TokenSubject, now: u64) -> Result<Cached, Report> {
        let claims = Claims::issue(
            Issue {
                issuer: self.issuer.clone(),
                audience: self.audience.clone(),
                user: subject.user.clone(),
                agent_id: subject.agent_id,
                agent_session_id: subject.agent_session_id,
                routine_id: subject.routine_id,
                ttl_secs: TOKEN_LIFETIME_SECS,
            },
            now,
        )
        .map_err(Report::new)?;
        let token = mint(&self.signer, &claims).await.map_err(Report::new)?;
        Ok(Cached {
            token: ConnectorToken::new(token),
            expires_at: claims.exp,
        })
    }
}

#[async_trait::async_trait]
impl<S: Signer + 'static> ConnectorTokens for SigningConnectorTokens<S> {
    #[tracing::instrument(
        name = "connector_token.token",
        skip_all,
        fields(kid = self.signer.kid(), cache_hit = Empty, agent_id = ?subject.agent_id, routine_id = ?subject.routine_id),
        err
    )]
    async fn token(&self, subject: &TokenSubject) -> Result<ConnectorToken, Report> {
        let now = self.clock.now();
        if let Some(token) = self.cached(subject, now) {
            tracing::Span::current().record("cache_hit", true);
            return Ok(token);
        }
        tracing::Span::current().record("cache_hit", false);

        let minted = self.mint(subject, now).await?;
        let token = minted.token.clone();
        self.store(subject, minted, now);
        Ok(token)
    }
}

/// Connector tokens signed with a local P-256 key: `pem` is its PKCS#8
/// PEM, `kid` the id the service's verifier knows its public half by.
pub(crate) fn local_connector_tokens(
    kid: &str,
    pem: &str,
    issuer: &str,
    audience: &str,
) -> Result<SigningConnectorTokens<PemSigner>, Report> {
    let signer = PemSigner::from_pkcs8_pem(kid, pem).map_err(Report::new)?;
    Ok(SigningConnectorTokens::new(
        signer,
        issuer,
        audience,
        Arc::new(SystemClock),
    ))
}

/// The KMS signer hosted environments will mint with (phase 3).
#[expect(dead_code, reason = "phase 3 composes it, once the KMS key exists")]
pub(crate) mod kms {
    use connector_token::{SignError, Signer};

    /// Signs with an asymmetric KMS key (`ECC_NIST_P256`, `Sign` with
    /// `ECDSA_SHA_256` over the raw signing input, the DER answer converted
    /// with `connector_token::der_signature_to_raw`), so the private key
    /// never leaves KMS and every mint is a CloudTrail event.
    ///
    /// Phase 3: the key and its policy don't exist yet, so this refuses to
    /// sign. Hosted processes keep the connector service unconfigured until
    /// it does.
    pub(crate) struct KmsSigner {
        key_id: String,
    }

    impl KmsSigner {
        /// The signer for the KMS key `key_id`, which is also the `kid`.
        pub(crate) fn new(key_id: impl Into<String>) -> Self {
            Self {
                key_id: key_id.into(),
            }
        }
    }

    impl Signer for KmsSigner {
        fn kid(&self) -> &str {
            &self.key_id
        }

        async fn sign(&self, _signing_input: &[u8]) -> Result<[u8; 64], SignError> {
            Err(SignError::Internal(rootcause::report!(
                "signing connector tokens with KMS arrives in phase 3"
            )))
        }
    }
}

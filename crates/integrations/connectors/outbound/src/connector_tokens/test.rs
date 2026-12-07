use super::*;
use connector_token::{PublicKey, Verifier, generate_keypair};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::atomic::{AtomicU64, Ordering};
use uuid::Uuid;

const ISSUER: &str = "authentication-service-local.example.com";
const START: u64 = 1_800_000_000;

struct FakeClock(AtomicU64);

impl Clock for FakeClock {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

impl FakeClock {
    fn set(&self, now: u64) {
        self.0.store(now, Ordering::SeqCst);
    }
}

struct Minter {
    tokens: SigningConnectorTokens<PemSigner>,
    clock: Arc<FakeClock>,
    verifier: Verifier,
}

fn minter() -> Minter {
    let pair = generate_keypair().unwrap();
    let signer = PemSigner::from_pkcs8_pem("local", &pair.private_pem).unwrap();
    let clock = Arc::new(FakeClock(AtomicU64::new(START)));
    let audience = connector_token_audience(Environment::Local);
    let verifier = Verifier::new(
        ISSUER,
        audience,
        &[PublicKey {
            kid: "local".to_owned(),
            pem: pair.public_pem,
        }],
    )
    .unwrap();
    Minter {
        tokens: SigningConnectorTokens::new(signer, ISSUER, audience, clock.clone()),
        clock,
        verifier,
    }
}

fn subject(email: &str) -> TokenSubject {
    TokenSubject::user(
        MacroUserIdStr::parse_from_str(&format!("macro|{email}"))
            .unwrap()
            .into_owned(),
    )
}

/// A token verifies with the service's verifier, for the subject asked,
/// with the full lifetime.
#[tokio::test]
async fn minted_token_verifies_for_its_subject() {
    let minter = minter();
    let mut asked = subject("owner@example.com");
    asked.agent_id = Some(Uuid::now_v7());
    asked.routine_id = Some(Uuid::now_v7());

    let token = minter.tokens.token(&asked).await.unwrap();
    let claims = minter.verifier.verify(token.expose(), START).unwrap();

    assert_eq!(claims.sub, asked.user);
    assert_eq!(claims.agent_id, asked.agent_id);
    assert_eq!(claims.agent_session_id, None);
    assert_eq!(claims.routine_id, asked.routine_id);
    assert_eq!(claims.aud, "connector-service-local");
    assert_eq!(claims.exp - claims.iat, TOKEN_LIFETIME_SECS);
}

/// The same subject gets the cached token until a minute before it
/// expires, then a new one.
#[tokio::test]
async fn cached_until_a_minute_before_expiry() {
    let minter = minter();
    let owner = subject("owner@example.com");
    let first = minter.tokens.token(&owner).await.unwrap();

    minter
        .clock
        .set(START + TOKEN_LIFETIME_SECS - REMINT_MARGIN_SECS - 1);
    assert_eq!(minter.tokens.token(&owner).await.unwrap(), first);

    minter
        .clock
        .set(START + TOKEN_LIFETIME_SECS - REMINT_MARGIN_SECS);
    let second = minter.tokens.token(&owner).await.unwrap();
    assert_ne!(second, first);
    let now = START + TOKEN_LIFETIME_SECS - REMINT_MARGIN_SECS;
    let claims = minter.verifier.verify(second.expose(), now).unwrap();
    assert_eq!(claims.iat, now);
}

/// Subjects that differ in any field get their own tokens.
#[tokio::test]
async fn distinct_subjects_get_distinct_tokens() {
    let minter = minter();
    let owner = subject("owner@example.com");
    let mut as_agent = owner.clone();
    as_agent.agent_id = Some(Uuid::now_v7());
    let mut in_session = as_agent.clone();
    in_session.agent_session_id = Some(Uuid::now_v7());
    let mut in_routine = owner.clone();
    in_routine.routine_id = Some(Uuid::now_v7());
    let other = subject("other@example.com");

    let mut tokens = Vec::new();
    for asked in [&owner, &as_agent, &in_session, &in_routine, &other] {
        let token = minter.tokens.token(asked).await.unwrap();
        let claims = minter.verifier.verify(token.expose(), START).unwrap();
        assert_eq!(claims.sub, asked.user);
        assert_eq!(claims.agent_id, asked.agent_id);
        assert_eq!(claims.agent_session_id, asked.agent_session_id);
        assert_eq!(claims.routine_id, asked.routine_id);
        tokens.push(token);
    }
    for (index, token) in tokens.iter().enumerate() {
        assert!(!tokens[index + 1..].contains(token));
    }
    // Each is cached on its own.
    assert_eq!(minter.tokens.token(&as_agent).await.unwrap(), tokens[1]);
}

/// A token for one deployment doesn't verify at another.
#[tokio::test]
async fn audience_is_per_environment() {
    let minter = minter();
    let token = minter
        .tokens
        .token(&subject("owner@example.com"))
        .await
        .unwrap();
    let pair = generate_keypair().unwrap();
    let dev = Verifier::new(
        ISSUER,
        connector_token_audience(Environment::Develop),
        &[PublicKey {
            kid: "local".to_owned(),
            pem: pair.public_pem,
        }],
    )
    .unwrap();
    assert!(dev.verify(token.expose(), START).is_err());
    assert_ne!(
        connector_token_audience(Environment::Develop),
        connector_token_audience(Environment::Production)
    );
}

/// The token never shows in `Debug`.
#[tokio::test]
async fn debug_redacts_the_token() {
    let minter = minter();
    let token = minter
        .tokens
        .token(&subject("owner@example.com"))
        .await
        .unwrap();
    assert_eq!(format!("{token:?}"), "ConnectorToken(***)");
}

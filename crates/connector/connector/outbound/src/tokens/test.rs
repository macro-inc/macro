use std::sync::Arc;

use connector_core::model::{Caller, Error};
use connector_core::ports::outbound::{Clock, MacroTokens};
use connector_token::{Claims, Issue, PemSigner, PublicKey, Verifier, generate_keypair, mint};
use macro_auth::macro_api_token::{EncodeMacroApiTokenArgs, encode_macro_api_token};
use macro_auth::middleware::decode_jwt::{MacroAccessToken, encode_test_session};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::ConnectorTokens;

const ISSUER: &str = "connector-test-issuer";
const AUDIENCE: &str = "connector-service-test";
const NOW: u64 = 1_800_000_000;
const KID: &str = "test";

/// The local stack's Macro API token key pair, as Macro's own tests use it.
const API_PRIVATE: &str = include_str!(
    "../../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
);

struct Fixed(u64);

impl Clock for Fixed {
    fn now(&self) -> u64 {
        self.0
    }
}

struct Keys {
    signer: PemSigner,
    public: PublicKey,
    tokens: ConnectorTokens,
}

impl Keys {
    /// The same keys, verifying at `now`.
    fn at(&self, now: u64) -> ConnectorTokens {
        let verifier = Verifier::new(ISSUER, AUDIENCE, std::slice::from_ref(&self.public));
        ConnectorTokens::new(verifier.unwrap(), Arc::new(Fixed(now)))
    }
}

fn keys(now: u64) -> Keys {
    let pair = generate_keypair().unwrap();
    let signer = PemSigner::from_pkcs8_pem(KID, &pair.private_pem).unwrap();
    let public = PublicKey {
        kid: KID.into(),
        pem: pair.public_pem,
    };
    let verifier = Verifier::new(ISSUER, AUDIENCE, std::slice::from_ref(&public)).unwrap();
    Keys {
        signer,
        public,
        tokens: ConnectorTokens::new(verifier, Arc::new(Fixed(now))),
    }
}

fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email(email).unwrap().into_owned()
}

fn issue(user: MacroUserIdStr<'static>) -> Issue {
    Issue {
        issuer: ISSUER.into(),
        audience: AUDIENCE.into(),
        user,
        agent_id: None,
        agent_session_id: None,
        routine_id: None,
        ttl_secs: 300,
    }
}

async fn token(keys: &Keys, issue: Issue) -> (Claims, String) {
    let claims = Claims::issue(issue, NOW).unwrap();
    let token = mint(&keys.signer, &claims).await.unwrap();
    (claims, token)
}

#[tokio::test]
async fn passes_the_contract() {
    let keys = keys(NOW);
    let alice = user("tokens-alice@example.com");
    let (_, valid) = token(&keys, issue(alice.clone())).await;
    connector_testkit::contracts::macro_tokens(&keys.tokens, &valid, &alice);
}

#[tokio::test]
async fn the_caller_carries_the_agent_routine_and_token_id() {
    let keys = keys(NOW);
    let (agent, routine) = (Uuid::now_v7(), Uuid::now_v7());
    let (claims, token) = token(
        &keys,
        Issue {
            agent_id: Some(agent),
            routine_id: Some(routine),
            ..issue(user("tokens-alice@example.com"))
        },
    )
    .await;
    assert_eq!(
        keys.tokens.verify_caller(&token),
        Ok(Caller {
            user: user("tokens-alice@example.com"),
            agent_id: Some(agent),
            routine_id: Some(routine),
            token_id: Some(claims.jti),
        })
    );
}

#[tokio::test]
async fn names_the_user_lowercased_as_macro_does() {
    let keys = keys(NOW);
    let shouted = MacroUserIdStr::parse_from_str("macro|Tokens-Bob@Example.com")
        .unwrap()
        .into_owned();
    let (_, token) = token(&keys, issue(shouted)).await;
    assert_eq!(
        keys.tokens.verify(&token),
        Ok(user("tokens-bob@example.com"))
    );
}

#[tokio::test]
async fn checks_expiry_against_the_clock() {
    let keys = keys(NOW);
    let (_, token) = token(&keys, issue(user("tokens-alice@example.com"))).await;
    assert!(keys.at(NOW + 299).verify(&token).is_ok());
    assert_eq!(
        keys.at(NOW + 3600).verify(&token),
        Err(Error::Invalid("the connector token is expired".into()))
    );
}

#[tokio::test]
async fn refuses_macro_session_and_api_tokens() {
    let keys = keys(NOW);
    let session = encode_test_session(
        &MacroAccessToken {
            aud: String::new(),
            exp: usize::MAX,
            tid: "tenant".into(),
            iss: String::new(),
            email: "tokens-alice@example.com".into(),
            fusion_user_id: "fusion-alice".into(),
            macro_user_id: "macro|tokens-alice@example.com".into(),
            macro_organization_id: None,
            root_macro_id: None,
        },
        "",
    )
    .unwrap();
    let api = encode_macro_api_token(EncodeMacroApiTokenArgs {
        fusionauth_id: "fusion-alice".into(),
        macro_user_id: "macro|tokens-alice@example.com".into(),
        organization_id: None,
        issuer: ISSUER.into(),
        private_key: API_PRIVATE.into(),
        expiry_seconds: 600,
        agent_id: None,
        agent_via: None,
        agent_correlation_id: None,
        agent_session_id: None,
        routine_id: None,
        routine_run: None,
        agent_scope: None,
    })
    .unwrap();
    for (what, token) in [
        ("a Macro session token", session),
        ("a Macro API token", api),
    ] {
        assert!(
            matches!(keys.tokens.verify(&token), Err(Error::Invalid(_))),
            "{what} must be Invalid"
        );
    }
}

#[tokio::test]
async fn refuses_another_audience() {
    let keys = keys(NOW);
    let (_, token) = token(
        &keys,
        Issue {
            audience: "connector-service-prod".into(),
            ..issue(user("tokens-alice@example.com"))
        },
    )
    .await;
    assert_eq!(
        keys.tokens.verify(&token),
        Err(Error::Invalid("the connector token is invalid".into()))
    );
}

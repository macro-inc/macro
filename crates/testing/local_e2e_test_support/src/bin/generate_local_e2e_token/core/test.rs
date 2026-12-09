use std::{cell::RefCell, num::NonZeroUsize};

use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};

use super::*;

fn sample_environment(config_expiry_seconds: Option<&str>) -> TokenEnvironment {
    TokenEnvironment {
        default_email: "e2e@macro.local".to_owned(),
        users: vec![
            SeedIdentity {
                email: "e2e@macro.local".to_owned(),
                user_id: "macro|e2e@macro.local".to_owned(),
                fusion_user_id: "00000000-0000-0000-0003-000000000001".to_owned(),
                macro_user_id: "00000000-0000-0000-0003-000000000001".to_owned(),
            },
            SeedIdentity {
                email: "bob@example.com".to_owned(),
                user_id: "macro|bob@example.com".to_owned(),
                fusion_user_id: "00000000-0000-0000-0003-000000000002".to_owned(),
                macro_user_id: "00000000-0000-0000-0003-000000000002".to_owned(),
            },
            SeedIdentity {
                email: "fallback-macro@example.com".to_owned(),
                user_id: "macro|fallback-macro@example.com".to_owned(),
                fusion_user_id: "   ".to_owned(),
                macro_user_id: "00000000-0000-0000-0003-000000000099".to_owned(),
            },
            SeedIdentity {
                email: "fallback-default@example.com".to_owned(),
                user_id: String::new(),
                fusion_user_id: String::new(),
                macro_user_id: String::new(),
            },
        ],
        config_expiry_seconds: config_expiry_seconds.map(str::to_owned),
    }
}

#[test]
fn resolves_default_manifest_user_claims() {
    let environment = sample_environment(None);

    let claims = resolve_claims(TokenRequest::default(), &environment).unwrap();

    assert_eq!(
        claims,
        ResolvedClaims {
            fusion_user_id: "00000000-0000-0000-0003-000000000001".to_owned(),
            macro_user_id: "macro|e2e@macro.local".to_owned(),
            organization_id: None,
            issuer: None,
            expiry_seconds: None,
        }
    );
}

#[test]
fn resolves_explicit_seeded_email() {
    let environment = sample_environment(None);
    let request = TokenRequest {
        email: Some("bob@example.com".to_owned()),
        ..TokenRequest::default()
    };

    let claims = resolve_claims(request, &environment).unwrap();

    assert_eq!(claims.macro_user_id, "macro|bob@example.com");
    assert_eq!(
        claims.fusion_user_id,
        "00000000-0000-0000-0003-000000000002"
    );
}

#[test]
fn falls_back_when_email_is_not_in_seed() {
    let environment = sample_environment(None);
    let request = TokenRequest {
        email: Some("custom@example.com".to_owned()),
        ..TokenRequest::default()
    };

    let claims = resolve_claims(request, &environment).unwrap();

    assert_eq!(claims.macro_user_id, "macro|custom@example.com");
    assert_eq!(claims.fusion_user_id, DEFAULT_FUSION_USER_ID);
}

#[test]
fn falls_back_to_seed_macro_user_id_and_default_when_seed_ids_are_blank() {
    let environment = sample_environment(None);

    let macro_fallback = resolve_claims(
        TokenRequest {
            email: Some("fallback-macro@example.com".to_owned()),
            ..TokenRequest::default()
        },
        &environment,
    )
    .unwrap();
    assert_eq!(
        macro_fallback.fusion_user_id,
        "00000000-0000-0000-0003-000000000099"
    );

    let default_fallback = resolve_claims(
        TokenRequest {
            email: Some("fallback-default@example.com".to_owned()),
            ..TokenRequest::default()
        },
        &environment,
    )
    .unwrap();
    assert_eq!(
        default_fallback.macro_user_id,
        "macro|fallback-default@example.com"
    );
    assert_eq!(default_fallback.fusion_user_id, DEFAULT_FUSION_USER_ID);
}

#[test]
fn explicit_request_fields_override_seed_and_config_values() {
    let environment = sample_environment(Some("not-a-number"));
    let request = TokenRequest {
        email: Some("bob@example.com".to_owned()),
        macro_user_id: Some(
            MacroUserIdStr::try_from("macro|override@example.com".to_owned()).unwrap(),
        ),
        fusion_user_id: Some("macro|override@example.com".to_owned()),
        expiry_seconds: NonZeroUsize::new(900),
        organization_id: Some(77),
        issuer: Some("local-custom".to_owned()),
    };

    let claims = resolve_claims(request, &environment).unwrap();

    assert_eq!(
        claims,
        ResolvedClaims {
            fusion_user_id: "macro|override@example.com".to_owned(),
            macro_user_id: "macro|override@example.com".to_owned(),
            organization_id: Some(77),
            issuer: Some("local-custom".to_owned()),
            expiry_seconds: NonZeroUsize::new(900),
        }
    );
}

#[test]
fn falls_back_to_config_expiry_seconds_when_cli_flag_is_absent() {
    let environment = sample_environment(Some("3600"));

    let claims = resolve_claims(TokenRequest::default(), &environment).unwrap();

    assert_eq!(claims.expiry_seconds, NonZeroUsize::new(3600));
}

#[test]
fn rejects_invalid_config_expiry_seconds_without_echoing_value() {
    for raw in ["0", "-5", "secret-like-invalid-value", ""] {
        let environment = sample_environment(Some(raw));

        let error = resolve_claims(TokenRequest::default(), &environment).unwrap_err();
        let message = error.to_string();

        assert!(message.contains(EXPIRY_SECONDS_ENV_KEY), "{message}");
        if !raw.is_empty() {
            assert!(!message.contains(raw), "{message}");
        }
    }
}

#[test]
fn matches_seeded_email_case_insensitively_and_normalizes_fallback_macro_user_id() {
    let environment = sample_environment(None);

    let seeded = resolve_claims(
        TokenRequest {
            email: Some("Bob@Example.COM".to_owned()),
            ..TokenRequest::default()
        },
        &environment,
    )
    .unwrap();
    assert_eq!(seeded.macro_user_id, "macro|bob@example.com");
    assert_eq!(
        seeded.fusion_user_id,
        "00000000-0000-0000-0003-000000000002"
    );

    let unseeded = resolve_claims(
        TokenRequest {
            email: Some("Alice@Example.COM".to_owned()),
            ..TokenRequest::default()
        },
        &environment,
    )
    .unwrap();
    assert_eq!(unseeded.macro_user_id, "macro|alice@example.com");
    assert_eq!(unseeded.fusion_user_id, DEFAULT_FUSION_USER_ID);
}

struct FakeSession {
    environment: TokenEnvironment,
    recorded: std::rc::Rc<RefCell<Option<ResolvedClaims>>>,
    token: String,
}

impl LocalTokenSession for FakeSession {
    fn environment(&self) -> &TokenEnvironment {
        &self.environment
    }

    fn encode_token(&self, claims: &ResolvedClaims) -> Result<String, Report> {
        *self.recorded.borrow_mut() = Some(claims.clone());
        Ok(self.token.clone())
    }
}

struct FakeProvider {
    result: Result<TokenEnvironment, &'static str>,
    recorded: std::rc::Rc<RefCell<Option<ResolvedClaims>>>,
    token: &'static str,
}

impl LocalTokenProvider for FakeProvider {
    type Session = FakeSession;

    fn load(&self) -> Result<Self::Session, Report> {
        let environment = self.result.clone().map_err(|msg| report!("{msg}"))?;
        Ok(FakeSession {
            environment,
            recorded: std::rc::Rc::clone(&self.recorded),
            token: self.token.to_owned(),
        })
    }
}

#[test]
fn generate_token_returns_encoded_token_and_propagates_errors() {
    let recorded = std::rc::Rc::new(RefCell::new(None));
    let ok_provider = FakeProvider {
        result: Ok(sample_environment(Some("600"))),
        recorded: std::rc::Rc::clone(&recorded),
        token: "header.payload.signature",
    };

    let token = generate_token(TokenRequest::default(), &ok_provider).unwrap();
    assert_eq!(token, "header.payload.signature");
    assert_eq!(
        *recorded.borrow(),
        Some(ResolvedClaims {
            fusion_user_id: "00000000-0000-0000-0003-000000000001".to_owned(),
            macro_user_id: "macro|e2e@macro.local".to_owned(),
            organization_id: None,
            issuer: None,
            expiry_seconds: NonZeroUsize::new(600),
        })
    );

    let invalid_recorded = std::rc::Rc::new(RefCell::new(None));
    let invalid_expiry_provider = FakeProvider {
        result: Ok(sample_environment(Some("0"))),
        recorded: std::rc::Rc::clone(&invalid_recorded),
        token: "unused",
    };
    let error = generate_token(TokenRequest::default(), &invalid_expiry_provider).unwrap_err();
    assert!(error.to_string().contains(EXPIRY_SECONDS_ENV_KEY));
    assert_eq!(*invalid_recorded.borrow(), None);

    let failing_provider = FakeProvider {
        result: Err("config load failed"),
        recorded: std::rc::Rc::new(RefCell::new(None)),
        token: "unused",
    };
    let error = generate_token(TokenRequest::default(), &failing_provider).unwrap_err();
    assert!(error.to_string().contains("config load failed"));
}

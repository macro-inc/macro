use super::*;
use feature_flags_core::FlagValue;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use std::sync::atomic::{AtomicUsize, Ordering};

// Deliberately implements only the per-user port: no service identity is needed.
struct UserFlags {
    result: Result<FlagSnapshot, String>,
    loads: AtomicUsize,
}
impl FeatureFlags for UserFlags {
    async fn load(&self, user: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
        assert_eq!(user.as_ref(), "macro|human@example.test");
        self.loads.fetch_add(1, Ordering::SeqCst);
        self.result
            .clone()
            .map_err(|_| rootcause::report!("synthetic flag load failure"))
    }
}

#[tokio::test]
async fn per_user_rollout_fails_closed_without_service_evaluation() {
    for configured in [false, true] {
        for result in [
            Ok(FlagSnapshot::new([(
                PASSWORDS_FLAG.into(),
                FlagValue::Boolean(false),
            )])),
            Ok(FlagSnapshot::default()),
            Ok(FlagSnapshot::new([(
                "enable-passwords".into(),
                FlagValue::Boolean(true),
            )])),
            Err("remote evaluation failed".to_owned()),
            Ok(FlagSnapshot::new([(
                PASSWORDS_FLAG.into(),
                FlagValue::Boolean(true),
            )])),
        ] {
            let failed = result.is_err();
            let enabled = result
                .as_ref()
                .is_ok_and(|flags| flags.is_enabled(PASSWORDS_FLAG));
            let availability = PasswordAvailability {
                flags: UserFlags {
                    result,
                    loads: AtomicUsize::new(0),
                },
                provider_configured: configured,
            };
            let actor = Actor {
                user_id: MacroUserIdStr::parse_from_str("macro|human@example.test")
                    .unwrap()
                    .into_owned(),
            };
            let admission = availability.require_enabled(&actor).await;
            if failed || (enabled && !configured) {
                assert!(matches!(admission, Err(Error::Unavailable)));
            } else if !enabled {
                assert!(matches!(admission, Err(Error::NotFound)));
            } else {
                assert!(admission.is_ok());
            }
            assert_eq!(availability.flags.loads.load(Ordering::SeqCst), 1);
        }
    }
}

#[test]
fn provider_readiness_never_loads_rollout_flags() {
    for configured in [false, true] {
        let availability = PasswordAvailability {
            flags: UserFlags {
                result: Err("must not be consulted".into()),
                loads: AtomicUsize::new(0),
            },
            provider_configured: configured,
        };
        assert_eq!(availability.require_provider().is_ok(), configured);
        assert_eq!(availability.flags.loads.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn agent_vault_requires_both_keys_of_the_given_user_and_fails_closed() {
    let keys = |teammates: bool, passwords: bool| {
        Ok(FlagSnapshot::new([
            (AGENT_TEAMMATES_FLAG.into(), FlagValue::Boolean(teammates)),
            (PASSWORDS_FLAG.into(), FlagValue::Boolean(passwords)),
        ]))
    };
    let only = |key: feature_flags_core::Flag| {
        Ok(FlagSnapshot::new([(key.into(), FlagValue::Boolean(true))]))
    };
    for (result, expected) in [
        (keys(true, true), true),
        (keys(false, true), false),
        (keys(true, false), false),
        // The retired agent vault flag turns nothing on.
        (
            Ok(FlagSnapshot::new([
                (PASSWORDS_FLAG.into(), FlagValue::Boolean(true)),
                ("enable-agent-vault".into(), FlagValue::Boolean(true)),
            ])),
            false,
        ),
        (only(PASSWORDS_FLAG), false),
        (only(AGENT_TEAMMATES_FLAG), false),
        (Ok(FlagSnapshot::default()), false),
        (Err("remote evaluation failed".to_owned()), false),
    ] {
        let availability = PasswordAvailability {
            flags: UserFlags {
                result,
                loads: AtomicUsize::new(0),
            },
            provider_configured: true,
        };
        let human = MacroUserIdStr::parse_from_str("macro|human@example.test")
            .unwrap()
            .into_owned();
        assert_eq!(availability.agent_vault_enabled(&human).await, expected);
        assert_eq!(availability.flags.loads.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn a_failed_owner_flag_load_is_not_found() {
    use crate::test_support::agent_vault::*;
    use passwords_core::agent::{
        AgentError,
        service::{AgentCall, SearchQuery},
    };
    use std::sync::Arc;

    struct FailingFlags;
    impl FeatureFlags for FailingFlags {
        async fn load(&self, _: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
            Err(rootcause::report!("synthetic flag load failure"))
        }
    }
    let mut vault = vault();
    vault.service.availability = Arc::new(PasswordAvailability {
        flags: FailingFlags,
        provider_configured: true,
    });
    let call = AgentCall {
        key_user: user(AGENT),
        team: TEAM,
        wake: Some(uuid::Uuid::now_v7().to_string()),
        run: None,
    };
    let result = vault
        .service
        .search(call, SearchQuery::parse(None, None, None))
        .await;
    assert!(matches!(result, Err(AgentError::NotFound)));
    assert_eq!(vault.agents.calls.load(Ordering::SeqCst), 0);
}

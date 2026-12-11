use super::*;
use token::MockMicrosoftTokenCipher;
use {
    feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
    feature_flags_core::fake::FakeFeatureFlags,
};

type Service = MicrosoftAuthService<
    MockMicrosoftGrantRepository,
    MockMicrosoftIdentityProvider,
    FakeFeatureFlags,
>;

fn attempt() -> LinkAttempt {
    LinkAttempt {
        id: macro_uuid::generate_uuid_v7(),
        owner: macro_uuid::generate_uuid_v7(),
        identity_provider_id: "microsoft".into(),
        redirect_uri: "https://auth.example.com/callback".into(),
        return_uri: Some("https://app.example.com".into()),
        verifier: Zeroizing::new("verifier".into()),
        nonce: "nonce".into(),
        calendar_requested: false,
        expires_at: Utc::now() + Duration::minutes(10),
    }
}

fn envelope() -> SealedEnvelope {
    serde_json::from_value(serde_json::json!({
        "version": 1,
        "ciphertext": vec![1_u8; 32],
        "encrypted_data_key": vec![2_u8; 32],
        "nonce": vec![3_u8; 12],
        "kms_key_id": "key",
    }))
    .expect("the envelope fixture should deserialize")
}

fn scopes() -> Vec<String> {
    [
        "User.Read",
        "Mail.ReadWrite",
        "Mail.Send",
        "MailboxSettings.ReadWrite",
        "Contacts.ReadWrite",
        "Calendars.ReadWrite",
    ]
    .map(str::to_owned)
    .to_vec()
}

#[tokio::test]
async fn mismatched_provider_is_rejected_before_code_exchange() {
    let pending = attempt();
    let id = pending.id;
    let mut repo = MockMicrosoftGrantRepository::new();
    repo.expect_claim_link()
        .once()
        .return_once(move |_| Ok(pending));
    repo.expect_abandon_link().once().returning(|_| Ok(()));
    let service = Service::new(
        repo,
        MockMicrosoftIdentityProvider::new(),
        Arc::new(MockMicrosoftTokenCipher::new()),
    );
    assert_eq!(
        service.complete_link(id, "google", "code").await,
        Err(MicrosoftAuthError::InvalidAttempt)
    );
}

#[tokio::test]
async fn verified_mailbox_never_changes_the_initiating_owner() {
    let pending = attempt();
    let id = pending.id;
    let owner = pending.owner;
    let mut repo = MockMicrosoftGrantRepository::new();
    repo.expect_claim_link()
        .once()
        .return_once(move |_| Ok(pending));
    let stored = Arc::new(Mutex::new(None));
    let recorded = stored.clone();
    repo.expect_complete_link()
        .once()
        .withf(move |attempt, identity, _, _, _| {
            attempt.owner == owner && identity.email == "other-mailbox@example.com"
        })
        .returning(move |_, _, _, _, digest| {
            *recorded.lock().unwrap() = Some(*digest);
            Ok(())
        });
    let mut provider = MockMicrosoftIdentityProvider::new();
    provider.expect_exchange().once().returning(|_, _| {
        Ok(VerifiedGrant {
            tenant_id: "tenant".into(),
            subject_id: "subject".into(),
            mailbox_id: "mailbox".into(),
            email: "other-mailbox@example.com".into(),
            scopes: scopes(),
            refresh_token: MicrosoftRefreshToken::new("refresh".into()),
        })
    });
    let mut cipher = MockMicrosoftTokenCipher::new();
    cipher
        .expect_encrypt()
        .once()
        .withf(move |actual, email, _| {
            actual == owner.to_string() && email == "other-mailbox@example.com"
        })
        .returning(|_, _, _| Ok(envelope()));
    let service = Service::new(repo, provider, Arc::new(cipher));
    let completed = service
        .complete_link(id, "microsoft", "code")
        .await
        .unwrap();
    assert_eq!(completed.return_uri, Some("https://app.example.com".into()));
    // The attempt stores only the digest of the token the browser receives.
    let digest = stored.lock().unwrap().expect("the digest was stored");
    assert!(digest.proves(&completed.completion));
}

#[tokio::test]
async fn partial_consent_is_not_persisted_as_full_parity_grant() {
    let pending = attempt();
    let id = pending.id;
    let mut repo = MockMicrosoftGrantRepository::new();
    repo.expect_claim_link()
        .once()
        .return_once(move |_| Ok(pending));
    repo.expect_abandon_link().once().returning(|_| Ok(()));
    let mut provider = MockMicrosoftIdentityProvider::new();
    provider.expect_exchange().once().returning(|_, _| {
        Ok(VerifiedGrant {
            tenant_id: "tenant".into(),
            subject_id: "subject".into(),
            mailbox_id: "mailbox".into(),
            email: "mailbox@example.com".into(),
            scopes: vec!["Mail.ReadWrite".into()],
            refresh_token: MicrosoftRefreshToken::new("refresh".into()),
        })
    });
    let service = Service::new(repo, provider, Arc::new(MockMicrosoftTokenCipher::new()));
    assert_eq!(
        service.complete_link(id, "microsoft", "code").await,
        Err(MicrosoftAuthError::MissingPermissions)
    );
}

#[tokio::test]
async fn lost_rotation_fence_never_returns_or_caches_the_access_token() {
    let mut repo = MockMicrosoftGrantRepository::new();
    repo.expect_active_grant().once().returning(|_, _, _| {
        Ok(StoredGrant {
            scopes: vec![
                "User.Read".into(),
                "Mail.ReadWrite".into(),
                "Mail.Send".into(),
            ],
            id: macro_uuid::generate_uuid_v7(),
            generation: 1,
            revision: 0,
            owner: "owner".into(),
            email: "mailbox@example.com".into(),
            envelope: envelope(),
            refresh_refused_at: None,
        })
    });
    repo.expect_acquire_refresh()
        .once()
        .returning(|_, _| Ok(true));
    repo.expect_finish_refresh()
        .once()
        .returning(|_, _, _, _| Ok(false));
    repo.expect_release_refresh()
        .once()
        .withf(|_, _, revoke| !revoke)
        .returning(|_, _, _| Ok(true));
    let mut provider = MockMicrosoftIdentityProvider::new();
    provider.expect_refresh().once().returning(|_| {
        Ok(RefreshedGrant {
            access_token: Zeroizing::new("must-not-escape".into()),
            refresh_token: None,
            expires_in: 3600,
            scopes: scopes(),
        })
    });
    let mut cipher = MockMicrosoftTokenCipher::new();
    cipher
        .expect_decrypt()
        .once()
        .returning(|_, _, _| Ok(MicrosoftRefreshToken::new("refresh".into())));
    let service = Service::new(repo, provider, Arc::new(cipher));
    assert!(matches!(
        service
            .access_token(macro_uuid::generate_uuid_v7(), 1, 1, false)
            .await,
        Err(MicrosoftAuthError::Busy)
    ));
    assert!(service.cache.lock().unwrap().is_empty());
}

#[tokio::test]
async fn revoked_grants_are_checked_before_cache_hits() {
    let grant_id = macro_uuid::generate_uuid_v7();
    let mut repo = MockMicrosoftGrantRepository::new();
    repo.expect_active_grant()
        .once()
        .returning(|_, _, _| Err(MicrosoftAuthError::ReauthorizationRequired));
    let service = Service::new(
        repo,
        MockMicrosoftIdentityProvider::new(),
        Arc::new(MockMicrosoftTokenCipher::new()),
    );
    service.cache.lock().unwrap().insert(
        (grant_id, 1),
        CachedToken {
            scopes: scopes(),
            value: Zeroizing::new("revoked".into()),
            expires_at: Utc::now() + Duration::hours(1),
        },
    );
    assert!(matches!(
        service
            .access_token(macro_uuid::generate_uuid_v7(), 1, 1, false)
            .await,
        Err(MicrosoftAuthError::ReauthorizationRequired)
    ));
}

#[test]
fn optional_permissions_never_revoke_a_working_mail_grant() {
    let core = vec![
        "User.Read".into(),
        "Mail.ReadWrite".into(),
        "Mail.Send".into(),
    ];
    assert!(has_required_scopes(&core));
    assert!(!has_required_scopes(&core[..2]));
    assert!(has_required_scopes(
        &core
            .iter()
            .map(|scope| format!("https://graph.microsoft.com/{scope}"))
            .collect::<Vec<_>>()
    ));
}

#[test]
fn graph_scope_spellings_have_one_persisted_representation() {
    assert_eq!(
        normalize_scopes(vec![
            "https://graph.microsoft.com/calendars.readwrite".into(),
            "Calendars.ReadWrite".into(),
            "MAIL.SEND".into()
        ]),
        vec!["Calendars.ReadWrite", "Mail.Send"]
    );
}

#[tokio::test]
async fn free_account_at_mixed_provider_limit_cannot_start_a_new_connection() {
    let mut repo = MockMicrosoftGrantRepository::new();
    repo.expect_connection_facts().once().returning(|_, _| {
        Ok(email_core::inbox_entitlement::InboxConnectionFacts {
            professional: false,
            accessible_inboxes: 2,
            reconnecting: false,
        })
    });
    let user = MacroUserIdStr::try_from("macro|person@example.com".to_string()).unwrap();
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        user.clone(),
        Ok(FlagSnapshot::new([(
            OUTLOOK_FLAG.into(),
            FlagValue::Boolean(true),
        )])),
    );
    let service = Service::new(
        repo,
        MockMicrosoftIdentityProvider::new(),
        Arc::new(MockMicrosoftTokenCipher::new()),
    )
    .with_feature_flags(flags);
    assert!(matches!(
        service
            .start_link(
                Uuid::now_v7(),
                &user,
                "https://macro.test/callback".into(),
                None,
                false,
                None
            )
            .await,
        Err(MicrosoftAuthError::PaymentRequired)
    ));
}

#[tokio::test]
async fn new_connections_need_the_switch_and_the_users_flag() {
    let user = MacroUserIdStr::try_from("macro|person@example.com".to_string()).unwrap();
    let cases = [
        // (switch, flags configured, the user's flag load, admitted)
        (
            true,
            true,
            Ok(FlagSnapshot::new([(
                OUTLOOK_FLAG.into(),
                FlagValue::Boolean(true),
            )])),
            true,
        ),
        (
            true,
            true,
            Ok(FlagSnapshot::new([(
                OUTLOOK_FLAG.into(),
                FlagValue::Boolean(false),
            )])),
            false,
        ),
        (true, true, Ok(FlagSnapshot::default()), false),
        (true, true, Err("PostHog unreachable".to_owned()), false),
        // No flag reader: closed, whatever the switch says.
        (true, false, Err("never loaded".to_owned()), false),
        (
            false,
            true,
            Ok(FlagSnapshot::new([(
                OUTLOOK_FLAG.into(),
                FlagValue::Boolean(true),
            )])),
            false,
        ),
        (false, false, Err("never loaded".to_owned()), false),
    ];
    for (switch, configured, load, admitted) in cases {
        let mut flags = FakeFeatureFlags::default();
        flags.set(user.clone(), load.clone());
        let service = Service::new(
            MockMicrosoftGrantRepository::new(),
            MockMicrosoftIdentityProvider::new(),
            Arc::new(MockMicrosoftTokenCipher::new()),
        )
        .with_connections_enabled(switch);
        let service = if configured {
            service.with_feature_flags(flags)
        } else {
            service
        };
        assert_eq!(
            service.new_connections_enabled(&user).await,
            admitted,
            "switch {switch}, configured {configured}, load {load:?}"
        );
    }
}

#[tokio::test]
async fn flagged_off_user_cannot_start_a_new_connection() {
    let user = MacroUserIdStr::try_from("macro|person@example.com".to_string()).unwrap();
    for load in [
        Ok(FlagSnapshot::new([(
            OUTLOOK_FLAG.into(),
            FlagValue::Boolean(false),
        )])),
        Err("PostHog unreachable".to_owned()),
    ] {
        let mut repo = MockMicrosoftGrantRepository::new();
        repo.expect_connection_facts().once().returning(|_, _| {
            Ok(email_core::inbox_entitlement::InboxConnectionFacts {
                professional: true,
                accessible_inboxes: 0,
                reconnecting: false,
            })
        });
        let mut flags = FakeFeatureFlags::default();
        flags.set(user.clone(), load);
        // No begin_link expectation: a refused start records no attempt.
        let service = Service::new(
            repo,
            MockMicrosoftIdentityProvider::new(),
            Arc::new(MockMicrosoftTokenCipher::new()),
        )
        .with_feature_flags(flags);
        assert!(matches!(
            service
                .start_link(
                    Uuid::now_v7(),
                    &user,
                    "https://macro.test/callback".into(),
                    None,
                    false,
                    None
                )
                .await,
            Err(MicrosoftAuthError::NotConfigured)
        ));
    }
}

#[tokio::test]
async fn flagged_on_user_starts_a_new_connection() {
    let user = MacroUserIdStr::try_from("macro|person@example.com".to_string()).unwrap();
    let mut repo = MockMicrosoftGrantRepository::new();
    repo.expect_connection_facts().once().returning(|_, _| {
        Ok(email_core::inbox_entitlement::InboxConnectionFacts {
            professional: true,
            accessible_inboxes: 0,
            reconnecting: false,
        })
    });
    repo.expect_begin_link().once().returning(|_| Ok(()));
    let mut provider = MockMicrosoftIdentityProvider::new();
    provider
        .expect_identity_provider_id()
        .once()
        .returning(|| Ok("microsoft".into()));
    provider
        .expect_authorize()
        .once()
        .returning(|_| Ok("https://login.example.com/authorize".into()));
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        user.clone(),
        Ok(FlagSnapshot::new([(
            OUTLOOK_FLAG.into(),
            FlagValue::Boolean(true),
        )])),
    );
    let service = Service::new(repo, provider, Arc::new(MockMicrosoftTokenCipher::new()))
        .with_feature_flags(flags);
    let started = service
        .start_link(
            Uuid::now_v7(),
            &user,
            "https://macro.test/callback".into(),
            None,
            false,
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        started.authorization_url,
        "https://login.example.com/authorize"
    );
}

#[tokio::test]
async fn reconnecting_an_inbox_never_depends_on_the_flag_or_the_switch() {
    let user = MacroUserIdStr::try_from("macro|person@example.com".to_string()).unwrap();
    let reconnect = Uuid::now_v7();
    for load in [
        Ok(FlagSnapshot::new([(
            OUTLOOK_FLAG.into(),
            FlagValue::Boolean(false),
        )])),
        Err("PostHog unreachable".to_owned()),
    ] {
        let mut repo = MockMicrosoftGrantRepository::new();
        repo.expect_connection_facts()
            .once()
            .withf(move |_, id| *id == Some(reconnect))
            .returning(|_, _| {
                Ok(email_core::inbox_entitlement::InboxConnectionFacts {
                    professional: false,
                    accessible_inboxes: 2,
                    reconnecting: true,
                })
            });
        repo.expect_begin_link().once().returning(|_| Ok(()));
        let mut provider = MockMicrosoftIdentityProvider::new();
        provider
            .expect_identity_provider_id()
            .once()
            .returning(|| Ok("microsoft".into()));
        provider
            .expect_authorize()
            .once()
            .returning(|_| Ok("https://login.example.com/authorize".into()));
        let mut flags = FakeFeatureFlags::default();
        flags.set(user.clone(), load);
        let service = Service::new(repo, provider, Arc::new(MockMicrosoftTokenCipher::new()))
            .with_connections_enabled(false)
            .with_feature_flags(flags);
        assert!(
            service
                .start_link(
                    Uuid::now_v7(),
                    &user,
                    "https://macro.test/callback".into(),
                    None,
                    false,
                    Some(reconnect),
                )
                .await
                .is_ok()
        );
    }
}

#[tokio::test]
async fn tokens_report_whether_the_cache_served_them() {
    let grant_id = macro_uuid::generate_uuid_v7();
    let mut repo = MockMicrosoftGrantRepository::new();
    repo.expect_active_grant()
        .times(2)
        .returning(move |_, _, _| {
            Ok(StoredGrant {
                scopes: scopes(),
                id: grant_id,
                generation: 1,
                revision: 0,
                owner: "owner".into(),
                email: "mailbox@example.com".into(),
                envelope: envelope(),
                refresh_refused_at: None,
            })
        });
    repo.expect_acquire_refresh()
        .once()
        .returning(|_, _| Ok(true));
    repo.expect_finish_refresh()
        .once()
        .returning(|_, _, _, _| Ok(true));
    let mut provider = MockMicrosoftIdentityProvider::new();
    provider.expect_refresh().once().returning(|_| {
        Ok(RefreshedGrant {
            access_token: Zeroizing::new("fresh".into()),
            refresh_token: None,
            expires_in: 3600,
            scopes: scopes(),
        })
    });
    let mut cipher = MockMicrosoftTokenCipher::new();
    cipher
        .expect_decrypt()
        .once()
        .returning(|_, _, _| Ok(MicrosoftRefreshToken::new("refresh".into())));
    let service = Service::new(repo, provider, Arc::new(cipher));
    let link = macro_uuid::generate_uuid_v7();

    let refreshed = service.access_token(link, 1, 1, false).await.unwrap();
    let cached = service.access_token(link, 1, 1, false).await.unwrap();

    assert!(!refreshed.cached);
    assert!(cached.cached);
    assert_eq!(cached.as_str(), "fresh");
}

fn grant_refused(at: Option<DateTime<Utc>>) -> StoredGrant {
    StoredGrant {
        scopes: scopes(),
        id: macro_uuid::generate_uuid_v7(),
        generation: 1,
        revision: 0,
        owner: "owner".into(),
        email: "mailbox@example.com".into(),
        envelope: envelope(),
        refresh_refused_at: at,
    }
}

#[tokio::test]
async fn a_refused_refresh_is_recorded_without_revoking_the_grant() {
    let mut repo = MockMicrosoftGrantRepository::new();
    repo.expect_active_grant()
        .once()
        .returning(|_, _, _| Ok(grant_refused(None)));
    repo.expect_acquire_refresh()
        .once()
        .returning(|_, _| Ok(true));
    repo.expect_release_refresh()
        .once()
        .withf(|_, _, refused| *refused)
        .returning(|_, _, _| Ok(true));
    let mut provider = MockMicrosoftIdentityProvider::new();
    provider
        .expect_refresh()
        .once()
        .returning(|_| Err(MicrosoftAuthError::ReauthorizationRequired));
    let mut cipher = MockMicrosoftTokenCipher::new();
    cipher
        .expect_decrypt()
        .once()
        .returning(|_, _, _| Ok(MicrosoftRefreshToken::new("refresh".into())));
    let service = Service::new(repo, provider, Arc::new(cipher));

    assert!(matches!(
        service
            .access_token(macro_uuid::generate_uuid_v7(), 1, 1, false)
            .await,
        Err(MicrosoftAuthError::ReauthorizationRequired)
    ));
}

#[tokio::test]
async fn a_grant_refused_within_the_hour_needs_reconnecting_without_asking_microsoft() {
    let mut repo = MockMicrosoftGrantRepository::new();
    repo.expect_active_grant()
        .times(2)
        .returning(|_, _, _| Ok(grant_refused(Some(Utc::now() - Duration::minutes(10)))));
    repo.expect_acquire_refresh().never();
    let mut provider = MockMicrosoftIdentityProvider::new();
    provider.expect_refresh().never();
    let service = Service::new(repo, provider, Arc::new(MockMicrosoftTokenCipher::new()));
    let link = macro_uuid::generate_uuid_v7();

    // A forced refresh waits out the hour too.
    for force_refresh in [false, true] {
        assert!(matches!(
            service.access_token(link, 1, 1, force_refresh).await,
            Err(MicrosoftAuthError::ReauthorizationRequired)
        ));
    }
}

#[tokio::test]
async fn a_grant_refused_over_an_hour_ago_refreshes_again_and_works() {
    let mut repo = MockMicrosoftGrantRepository::new();
    repo.expect_active_grant()
        .once()
        .returning(|_, _, _| Ok(grant_refused(Some(Utc::now() - Duration::minutes(61)))));
    repo.expect_acquire_refresh()
        .once()
        .returning(|_, _| Ok(true));
    repo.expect_finish_refresh()
        .once()
        .returning(|_, _, _, _| Ok(true));
    let mut provider = MockMicrosoftIdentityProvider::new();
    provider.expect_refresh().once().returning(|_| {
        Ok(RefreshedGrant {
            access_token: Zeroizing::new("working-again".into()),
            refresh_token: None,
            expires_in: 3600,
            scopes: scopes(),
        })
    });
    let mut cipher = MockMicrosoftTokenCipher::new();
    cipher
        .expect_decrypt()
        .once()
        .returning(|_, _, _| Ok(MicrosoftRefreshToken::new("refresh".into())));
    let service = Service::new(repo, provider, Arc::new(cipher));

    let token = service
        .access_token(macro_uuid::generate_uuid_v7(), 1, 1, false)
        .await
        .unwrap();
    assert_eq!(token.as_str(), "working-again");
}

#[tokio::test]
async fn a_refusal_another_replica_recorded_answers_before_a_cached_token() {
    let grant_id = macro_uuid::generate_uuid_v7();
    let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut repo = MockMicrosoftGrantRepository::new();
    let counted = reads.clone();
    repo.expect_active_grant()
        .times(2)
        .returning(move |_, _, _| {
            let refused = (counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0)
                .then(|| Utc::now() - Duration::minutes(5));
            Ok(StoredGrant {
                id: grant_id,
                ..grant_refused(refused)
            })
        });
    repo.expect_acquire_refresh()
        .once()
        .returning(|_, _| Ok(true));
    repo.expect_finish_refresh()
        .once()
        .returning(|_, _, _, _| Ok(true));
    let mut provider = MockMicrosoftIdentityProvider::new();
    provider.expect_refresh().once().returning(|_| {
        Ok(RefreshedGrant {
            access_token: Zeroizing::new("cached-here".into()),
            refresh_token: None,
            expires_in: 3600,
            scopes: scopes(),
        })
    });
    let mut cipher = MockMicrosoftTokenCipher::new();
    cipher
        .expect_decrypt()
        .once()
        .returning(|_, _, _| Ok(MicrosoftRefreshToken::new("refresh".into())));
    let service = Service::new(repo, provider, Arc::new(cipher));
    let link = macro_uuid::generate_uuid_v7();

    assert!(service.access_token(link, 1, 1, false).await.is_ok());
    assert!(matches!(
        service.access_token(link, 1, 1, false).await,
        Err(MicrosoftAuthError::ReauthorizationRequired)
    ));
}

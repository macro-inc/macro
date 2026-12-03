use entity_access::domain::models::AccessError;

use super::can_view_from;

#[test]
fn a_malformed_or_missing_link_is_one_the_user_cannot_see() {
    assert!(!can_view_from(Err(AccessError::BadRequest("invalid entity id"))).unwrap());
    assert!(!can_view_from(Err(AccessError::NotFound("chat"))).unwrap());
    assert!(!can_view_from(Err(AccessError::Unauthorized)).unwrap());
    assert!(can_view_from(Ok(true)).unwrap());
    assert!(!can_view_from(Ok(false)).unwrap());
}

#[test]
fn a_failed_access_check_is_an_error() {
    assert!(can_view_from(Err(AccessError::internal("database down"))).is_err());
}

mod agent_session_settings {
    use super::super::EntityAccessLinks;
    use entity_access::domain::service::EntityAccessServiceImpl;
    use entity_access::outbound::PgAccessRepository;
    use macro_db_migrator::MACRO_DB_MIGRATIONS;
    use macro_user_id::user_id::MacroUserIdStr;
    use notification::domain::agent_session_settings::{
        AgentSessionNotificationKind, AgentSessionNotificationSettings,
        AgentSessionNotificationSettingsService, AgentSessionSettingsWriteError,
    };
    use notification::outbound::agent_session_settings::PgAgentSessionNotificationSettingsRepository;
    use sqlx::PgPool;
    use std::collections::BTreeSet;
    use uuid::Uuid;

    /// Shared with user-2, who can view it.
    const SHARED: Uuid = Uuid::from_u128(0x77777777_0000_0000_0000_000000000001);
    /// user-1's alone.
    const PRIVATE: Uuid = Uuid::from_u128(0x77777777_0000_0000_0000_000000000002);

    fn user(n: u8) -> MacroUserIdStr<'static> {
        let id = match n {
            1 => "macro|user-1@example.com",
            _ => "macro|user-2@example.com",
        };
        MacroUserIdStr::parse_from_str(id).unwrap()
    }

    fn turn_ends_off() -> AgentSessionNotificationSettings {
        AgentSessionNotificationSettings::with_disabled(&BTreeSet::from([
            AgentSessionNotificationKind::TurnEnded,
        ]))
    }

    #[sqlx::test(
        migrator = "MACRO_DB_MIGRATIONS",
        fixtures(path = "../../../../fixtures", scripts("ping_links"))
    )]
    async fn settings_are_only_for_sessions_the_user_can_see(pool: PgPool) {
        let service = AgentSessionNotificationSettingsService::new(
            PgAgentSessionNotificationSettingsRepository(pool.clone()),
            EntityAccessLinks(EntityAccessServiceImpl::new(PgAccessRepository::new(
                pool.clone(),
            ))),
        );

        // Someone else's session answers exactly like one that doesn't
        // exist, whatever is asked for, and stores nothing.
        for session in [PRIVATE, Uuid::now_v7()] {
            for settings in [turn_ends_off(), AgentSessionNotificationSettings::default()] {
                assert!(matches!(
                    service.set(user(2), session, settings).await,
                    Err(AgentSessionSettingsWriteError::UnknownSession)
                ));
            }
        }
        assert!(service.list(user(2)).await.unwrap().is_empty());

        // A session shared with them, and the owner's own, take settings.
        service.set(user(2), SHARED, turn_ends_off()).await.unwrap();
        service
            .set(user(1), PRIVATE, turn_ends_off())
            .await
            .unwrap();
        assert_eq!(
            service
                .list(user(2))
                .await
                .unwrap()
                .into_keys()
                .collect::<Vec<_>>(),
            vec![SHARED]
        );
    }
}

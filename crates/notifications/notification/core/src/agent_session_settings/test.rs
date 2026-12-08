use super::*;
use cowlike::CowLike;

#[test]
fn kinds_use_their_event_types_on_the_wire() {
    for (kind, event_type) in [
        (
            AgentSessionNotificationKind::TurnEnded,
            "agent_session_settled",
        ),
        (
            AgentSessionNotificationKind::WaitingForInput,
            "agent_session_waiting_for_input",
        ),
        (AgentSessionNotificationKind::Ping, "ping"),
    ] {
        assert_eq!(<&'static str>::from(kind), event_type);
        assert_eq!(event_type.parse::<AgentSessionNotificationKind>(), Ok(kind));
        assert_eq!(
            serde_json::to_value(kind).unwrap(),
            serde_json::json!(event_type)
        );
    }
    assert!(
        "agent_session_mentioned"
            .parse::<AgentSessionNotificationKind>()
            .is_err()
    );
}

#[test]
fn an_untouched_session_notifies_for_every_kind() {
    let settings = AgentSessionNotificationSettings::default();

    assert!(AgentSessionNotificationKind::iter().all(|kind| settings.allows(kind)));
    assert!(settings.disabled().is_empty());
}

#[test]
fn disabled_kinds_round_trip() {
    let off = BTreeSet::from([AgentSessionNotificationKind::TurnEnded]);
    let settings = AgentSessionNotificationSettings::with_disabled(&off);

    assert!(!settings.allows(AgentSessionNotificationKind::TurnEnded));
    assert!(settings.allows(AgentSessionNotificationKind::WaitingForInput));
    assert!(settings.allows(AgentSessionNotificationKind::Ping));
    assert_eq!(settings.disabled(), off);
}

/// Records every write; nothing is stored.
#[derive(Default)]
struct RecordingRepository {
    writes: std::sync::Mutex<Vec<Uuid>>,
}

impl AgentSessionNotificationSettingsRepository for RecordingRepository {
    async fn list(
        &self,
        _user: MacroUserIdStr<'_>,
    ) -> Result<BTreeMap<Uuid, AgentSessionNotificationSettings>, Report> {
        Ok(BTreeMap::new())
    }

    async fn set(
        &self,
        _user: MacroUserIdStr<'_>,
        session_id: Uuid,
        settings: &AgentSessionNotificationSettings,
    ) -> Result<AgentSessionNotificationSettings, AgentSessionSettingsWriteError> {
        self.writes.lock().unwrap().push(session_id);
        Ok(settings.clone())
    }
}

/// Sees exactly the listed sessions, or fails every check.
enum Visible {
    Only(Vec<Uuid>),
    Failing,
}

impl AgentSessionVisibility for Visible {
    async fn can_view(&self, _user: MacroUserIdStr<'_>, session_id: Uuid) -> Result<bool, Report> {
        match self {
            Visible::Only(sessions) => Ok(sessions.contains(&session_id)),
            Visible::Failing => Err(rootcause::report!("access check failed")),
        }
    }
}

fn alice() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|alice@example.com")
        .unwrap()
        .into_owned()
}

#[tokio::test]
async fn a_session_the_user_cannot_see_is_unknown_and_nothing_is_written() {
    let visible = Uuid::now_v7();
    let hidden = Uuid::now_v7();
    let service = AgentSessionNotificationSettingsService::new(
        RecordingRepository::default(),
        Visible::Only(vec![visible]),
    );

    for settings in [
        AgentSessionNotificationSettings::default(),
        AgentSessionNotificationSettings::with_disabled(&BTreeSet::from([
            AgentSessionNotificationKind::TurnEnded,
        ])),
    ] {
        assert!(matches!(
            service.set(alice(), hidden, settings.clone()).await,
            Err(AgentSessionSettingsWriteError::UnknownSession)
        ));
        assert!(service.set(alice(), visible, settings).await.is_ok());
    }
    assert_eq!(
        *service.repository.writes.lock().unwrap(),
        vec![visible, visible]
    );
}

#[tokio::test]
async fn a_failed_access_check_is_an_error_not_a_write() {
    let service = AgentSessionNotificationSettingsService::new(
        RecordingRepository::default(),
        Visible::Failing,
    );

    let result = service
        .set(
            alice(),
            Uuid::now_v7(),
            AgentSessionNotificationSettings::default(),
        )
        .await;

    assert!(matches!(
        result,
        Err(AgentSessionSettingsWriteError::Access(_))
    ));
    assert!(service.repository.writes.lock().unwrap().is_empty());
}

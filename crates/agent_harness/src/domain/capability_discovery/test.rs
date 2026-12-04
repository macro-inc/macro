use std::sync::Mutex;
use std::time::Duration;

use agent_client_protocol::schema::v1::{
    SessionConfigOption, SessionConfigSelectOption, SessionConfigValueId,
};

use super::*;

const DEADLINES: ProbeDeadlines = ProbeDeadlines {
    hosted: Duration::from_secs(1),
    macrod: Duration::from_secs(1),
};

fn caller() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("models@example.com").unwrap()
}

fn options() -> Vec<SessionConfigOption> {
    vec![SessionConfigOption::select(
        "model",
        "Model",
        SessionConfigValueId::new("fast"),
        vec![SessionConfigSelectOption::new("fast", "Fast")],
    )]
}

struct Access(bool);

impl HarnessCapabilityAccess for Access {
    async fn can_use(
        &self,
        _caller: &MacroUserIdStr<'static>,
        _harness: HarnessId,
    ) -> Result<bool, String> {
        Ok(self.0)
    }
}

struct Probe<Target> {
    targets: Mutex<Vec<Target>>,
    result: fn() -> Result<RawCapabilityProbe, CapabilityProbeError>,
}

impl<Target> Probe<Target> {
    fn new(result: fn() -> Result<RawCapabilityProbe, CapabilityProbeError>) -> Self {
        Self {
            targets: Mutex::new(Vec::new()),
            result,
        }
    }

    fn calls(&self) -> usize {
        self.targets.lock().unwrap().len()
    }
}

impl<Target: Clone + Send + Sync + 'static> CapabilityProbe for Probe<Target> {
    type Target = Target;

    async fn probe(
        &self,
        target: &Target,
        _model: Option<&str>,
    ) -> Result<RawCapabilityProbe, CapabilityProbeError> {
        self.targets.lock().unwrap().push(target.clone());
        (self.result)()
    }
}

fn available() -> Result<RawCapabilityProbe, CapabilityProbeError> {
    Ok(RawCapabilityProbe::Options(options()))
}

fn unsupported() -> Result<RawCapabilityProbe, CapabilityProbeError> {
    Ok(RawCapabilityProbe::Unsupported)
}

struct HangingCursor;

impl CapabilityProbe for HangingCursor {
    type Target = MacroUserIdStr<'static>;

    async fn probe(
        &self,
        _caller: &MacroUserIdStr<'static>,
        _model: Option<&str>,
    ) -> Result<RawCapabilityProbe, CapabilityProbeError> {
        std::future::pending().await
    }
}

#[tokio::test]
async fn macrod_authorizes_before_dispatch_and_projects_the_catalog() {
    let in_memory = Probe::new(unsupported);
    let cursor = Probe::new(unsupported);
    let macrod = Probe::new(available);
    let service =
        AgentCapabilitiesServiceImpl::new(Access(true), in_memory, cursor, macrod, DEADLINES);

    let result = service
        .load(
            caller(),
            DiscoverAgentCapabilities {
                harness: CapabilityHarness::Macrod,
                harness_id: Some(HarnessId::TEST_A),
                model: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(result.config_options[0].id, "model");
    assert_eq!(service.in_memory.calls(), 0);
    assert_eq!(service.cursor.calls(), 0);
    assert_eq!(service.macrod.calls(), 1);
    assert_eq!(
        *service.macrod.targets.lock().unwrap(),
        vec![HarnessId::TEST_A]
    );
}

#[tokio::test]
async fn invisible_macrod_is_forbidden_without_probing() {
    let service = AgentCapabilitiesServiceImpl::new(
        Access(false),
        Probe::new(unsupported),
        Probe::new(unsupported),
        Probe::new(available),
        DEADLINES,
    );

    let result = service
        .load(
            caller(),
            DiscoverAgentCapabilities {
                harness: CapabilityHarness::Macrod,
                harness_id: Some(HarnessId::TEST_A),
                model: None,
            },
        )
        .await;

    assert!(matches!(
        result,
        Err(DiscoverAgentCapabilitiesError::Forbidden)
    ));
    assert_eq!(service.macrod.calls(), 0);
}

#[tokio::test]
async fn unsupported_provider_returns_the_supported_response_shape() {
    let service = AgentCapabilitiesServiceImpl::new(
        Access(true),
        Probe::new(unsupported),
        Probe::new(available),
        Probe::new(available),
        DEADLINES,
    );

    let result = service
        .load(
            caller(),
            DiscoverAgentCapabilities {
                harness: CapabilityHarness::InMemory,
                harness_id: None,
                model: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(result, AgentCapabilities::unsupported());
    assert_eq!(service.in_memory.calls(), 1);
    assert_eq!(*service.in_memory.targets.lock().unwrap(), vec![caller()]);
    assert_eq!(service.cursor.calls(), 0);
}

#[tokio::test]
async fn cursor_receives_the_authenticated_caller() {
    let service = AgentCapabilitiesServiceImpl::new(
        Access(false),
        Probe::new(unsupported),
        Probe::new(available),
        Probe::new(unsupported),
        DEADLINES,
    );

    let result = service
        .load(
            caller(),
            DiscoverAgentCapabilities {
                harness: CapabilityHarness::Cursor,
                harness_id: None,
                model: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(result.config_options[0].id, "model");
    assert_eq!(*service.cursor.targets.lock().unwrap(), vec![caller()]);
    assert_eq!(service.in_memory.calls(), 0);
    assert_eq!(service.macrod.calls(), 0);
}

#[tokio::test]
async fn invalid_targets_are_rejected_without_probing() {
    let service = AgentCapabilitiesServiceImpl::new(
        Access(true),
        Probe::new(available),
        Probe::new(available),
        Probe::new(available),
        DEADLINES,
    );

    for (harness, harness_id) in [
        (CapabilityHarness::Macrod, None),
        (CapabilityHarness::InMemory, Some(HarnessId::TEST_A)),
        (CapabilityHarness::Cursor, Some(HarnessId::TEST_A)),
    ] {
        let result = service
            .load(
                caller(),
                DiscoverAgentCapabilities {
                    harness,
                    harness_id,
                    model: None,
                },
            )
            .await;
        assert!(matches!(
            result,
            Err(DiscoverAgentCapabilitiesError::BadRequest(_))
        ));
    }

    assert_eq!(service.in_memory.calls(), 0);
    assert_eq!(service.cursor.calls(), 0);
    assert_eq!(service.macrod.calls(), 0);
}

#[tokio::test]
async fn cursor_probe_obeys_the_service_timeout() {
    let service = AgentCapabilitiesServiceImpl::new(
        Access(true),
        Probe::new(unsupported),
        HangingCursor,
        Probe::new(unsupported),
        ProbeDeadlines {
            hosted: Duration::from_millis(1),
            macrod: Duration::from_secs(1),
        },
    );

    let result = service
        .load(
            caller(),
            DiscoverAgentCapabilities {
                harness: CapabilityHarness::Cursor,
                harness_id: None,
                model: None,
            },
        )
        .await;

    assert!(matches!(
        result,
        Err(DiscoverAgentCapabilitiesError::Timeout)
    ));
}

fn credential_rejected() -> Result<RawCapabilityProbe, CapabilityProbeError> {
    Err(CapabilityProbeError::CredentialRejected(
        "reconnect".to_owned(),
    ))
}

#[tokio::test]
async fn a_rejected_cursor_credential_is_not_a_probe_failure() {
    let service = AgentCapabilitiesServiceImpl::new(
        Access(true),
        Probe::new(unsupported),
        Probe::new(credential_rejected),
        Probe::new(unsupported),
        DEADLINES,
    );

    let result = service
        .load(
            caller(),
            DiscoverAgentCapabilities {
                harness: CapabilityHarness::Cursor,
                harness_id: None,
                model: Some("fast".to_owned()),
            },
        )
        .await;

    assert!(
        matches!(&result, Err(DiscoverAgentCapabilitiesError::CredentialRejected(message)) if message == "reconnect"),
        "got {result:?}"
    );
}

/// A machine whose agent takes 20 s to report its session settings.
struct SlowMacrod;

impl CapabilityProbe for SlowMacrod {
    type Target = HarnessId;

    async fn probe(
        &self,
        _harness: &HarnessId,
        _model: Option<&str>,
    ) -> Result<RawCapabilityProbe, CapabilityProbeError> {
        tokio::time::sleep(Duration::from_secs(20)).await;
        available()
    }
}

#[tokio::test(start_paused = true)]
async fn a_machine_is_discovered_within_its_own_deadline() {
    let service = AgentCapabilitiesServiceImpl::new(
        Access(true),
        Probe::new(unsupported),
        Probe::new(unsupported),
        SlowMacrod,
        ProbeDeadlines {
            hosted: Duration::from_secs(10),
            macrod: Duration::from_secs(50),
        },
    );

    let result = service
        .load(
            caller(),
            DiscoverAgentCapabilities {
                harness: CapabilityHarness::Macrod,
                harness_id: Some(HarnessId::TEST_A),
                model: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(result.config_options[0].id, "model");
}

use agent_git_core::models::AgentGitError;
use agent_harness_rpc::ErrorCode;
use agent_harness_rpc::api::{MacroUserIdStr, PersonaSeed, RepoToken};

fn seed(voice: Option<&str>) -> PersonaSeed {
    PersonaSeed {
        creator_id: Some(MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap()),
        name: "Ada".to_owned(),
        job_description: "Triage the inbox".to_owned(),
        personality: "Brief".to_owned(),
        voice: voice.map(str::to_owned),
    }
}

#[test]
fn an_agent_git_refusal_keeps_its_meaning_and_a_fault_says_nothing_more() {
    for (error, code) in [
        (AgentGitError::NotFound, ErrorCode::NotFound),
        (AgentGitError::TeamMismatch, ErrorCode::TeamMismatch),
        (AgentGitError::InvalidToken, ErrorCode::InvalidToken),
        (AgentGitError::MissingCreator, ErrorCode::MissingCreator),
        (AgentGitError::RepoBusy, ErrorCode::Busy),
        (AgentGitError::ServerBusy, ErrorCode::Busy),
        (AgentGitError::PushRateLimited, ErrorCode::Internal),
    ] {
        assert_eq!(super::git_error(error).code, code);
    }
    let fault = super::git_error(AgentGitError::Internal(rootcause::report!(
        "disk at /var/repos/secret is full"
    )));
    assert_eq!(fault.code, ErrorCode::Internal);
    assert_eq!(fault.message, "agent repo request failed");
}

#[test]
fn a_seed_reaches_agent_git_intact_and_a_bad_voice_is_invalid() {
    let converted = super::seed(seed(Some("aura-2-thalia-en"))).unwrap();
    assert_eq!(converted.name, "Ada");
    assert_eq!(
        converted.voice.map(|voice| voice.as_str().to_owned()),
        Some("aura-2-thalia-en".to_owned())
    );
    assert_eq!(super::seed(seed(None)).unwrap().voice, None);

    let refused = super::seed(seed(Some("thalia"))).unwrap_err();
    assert_eq!(refused.code, ErrorCode::InvalidRequest);
}

#[test]
fn only_a_well_formed_repo_token_reaches_agent_git() {
    let token = agent_credentials::RepoToken::generate();
    let parsed = super::repo_token(&RepoToken::new(token.expose()).unwrap()).unwrap();
    assert_eq!(parsed, token);

    let refused = super::repo_token(&RepoToken::new("mrt_short").unwrap()).unwrap_err();
    assert_eq!(refused.code, ErrorCode::InvalidRequest);
}

#[test]
fn a_draining_replica_is_retryable_and_other_session_failures_are_internal() {
    let id = agent_session_core::model::AgentSessionId::new_from_uuid(uuid::Uuid::now_v7());
    assert_eq!(
        super::session_error(
            &agent_session_core::error::AgentSessionError::Draining(id),
            "x"
        )
        .code,
        ErrorCode::Busy
    );
    assert_eq!(
        super::session_error(
            &agent_session_core::error::AgentSessionError::FencedOut(id),
            "x"
        )
        .code,
        ErrorCode::Internal
    );
}

#[test]
fn a_connector_failure_keeps_the_class_the_connectors_routes_answer() {
    use connectors_core::models::ConnectorsError;
    assert_eq!(
        super::connectors_error(&ConnectorsError::EmptyName).code,
        ErrorCode::InvalidRequest
    );
    assert_eq!(
        super::connectors_error(&ConnectorsError::Internal(rootcause::report!("down"))).code,
        ErrorCode::Internal
    );
}

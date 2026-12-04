use super::*;
use axum::response::IntoResponse;
use macro_authorization::CODE_EXECUTION_HEADER;

#[test]
fn a_program_cannot_send_without_the_users_quoted_approval() {
    let mut program = HeaderMap::new();
    program.insert(CODE_EXECUTION_HEADER, "1".parse().unwrap());
    let browser = HeaderMap::new();

    let refusal = refuse_program_send(CredentialAttribution::Person, &program, None).unwrap_err();
    assert_eq!(refusal.into_response().status(), StatusCode::FORBIDDEN);
    assert!(matches!(
        refuse_program_send(CredentialAttribution::Agent, &browser, None),
        Err(SendMessageError::ConfirmationRequired)
    ));
    assert!(matches!(
        refuse_program_send(CredentialAttribution::Person, &program, Some("  ")),
        Err(SendMessageError::ConfirmationRequired)
    ));
    assert!(
        refuse_program_send(
            CredentialAttribution::Person,
            &program,
            Some("yes, send it")
        )
        .is_ok()
    );
    assert!(refuse_program_send(CredentialAttribution::Person, &browser, None).is_ok());
}

/// Owner routines send email on a schedule: a signed owner routine token is
/// not refused here, even from a code step whose runtime marks every request
/// as code execution; an agent's token is, header or not.
#[test]
fn a_routine_owner_token_may_send() {
    let mut code_step = HeaderMap::new();
    code_step.insert(
        macro_authorization::CODE_EXECUTION_HEADER,
        "1".parse().unwrap(),
    );
    for headers in [HeaderMap::new(), code_step.clone()] {
        assert!(refuse_program_send(CredentialAttribution::Routine, &headers, None).is_ok());
        assert!(refuse_program_send(CredentialAttribution::Agent, &headers, None).is_err());
    }
}

#[test]
fn a_busy_inbox_answers_conflict_on_draft_send_and_thread_routes() {
    use crate::inbound::axum::{
        draft_router::CreateDraftError, thread_labels_router::UpdateThreadLabelError,
    };
    for response in [
        CreateDraftError::from(EmailErr::Contended).into_response(),
        SendMessageError::from(EmailErr::Contended).into_response(),
        UpdateThreadLabelError::from(EmailErr::Contended).into_response(),
    ] {
        assert_eq!(response.status(), StatusCode::CONFLICT);
    }
}

#[test]
fn a_failed_markdown_render_answers_bad_gateway_on_draft_and_send_routes() {
    use crate::inbound::axum::draft_router::CreateDraftError;
    let failed = || EmailErr::BodyRenderFailed(anyhow::anyhow!("lexical answered 500"));
    for response in [
        CreateDraftError::from(failed()).into_response(),
        SendMessageError::from(failed()).into_response(),
    ] {
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    }
}

#[test]
fn draft_and_send_requests_carry_a_markdown_body_to_the_domain() {
    use crate::inbound::axum::api_types::{CreateDraftRequest, SendMessageRequest};
    let content = serde_json::json!({ "subject": "Steps", "body_markdown": "1. **First**" });

    let draft: CreateDraftRequest =
        serde_json::from_value(serde_json::json!({ "draft": content })).unwrap();
    let send: SendMessageRequest =
        serde_json::from_value(serde_json::json!({ "message": content })).unwrap();

    for input in [draft.into_domain().unwrap(), send.into_domain().unwrap()] {
        assert_eq!(input.body_markdown.as_deref(), Some("1. **First**"));
        assert_eq!(input.body_text, None);
    }
}

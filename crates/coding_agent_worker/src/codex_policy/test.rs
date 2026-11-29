use super::*;
use serde_json::json;

/// Codex's constraint error as codex-acp 1.8.0 relays it, with a synthetic
/// policy path.
const DENIAL: &str = "invalid thread settings override: invalid value for `sandbox_mode`: \
     `WorkspaceWrite` is not in the allowed set [ReadOnly, DangerFullAccess] \
     (set by /etc/codex/requirements.toml)";

fn prompt_error(code: i64, data: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 7,
        "error": {"code": code, "message": "Internal error", "data": data},
    })
}

#[test]
fn parses_the_requested_and_allowed_modes() {
    assert_eq!(
        SandboxModeDenial::parse(DENIAL),
        Some(SandboxModeDenial {
            requested: CodexSandboxMode::WorkspaceWrite,
            allowed: vec![
                CodexSandboxMode::ReadOnly,
                CodexSandboxMode::DangerFullAccess
            ],
        })
    );
}

#[test]
fn parses_the_bare_constraint_and_other_sources() {
    assert_eq!(
        SandboxModeDenial::parse(
            "invalid value for `sandbox_mode`: `DangerFullAccess` is not in the allowed set \
             [ReadOnly] (set by cloud requirements)"
        ),
        Some(SandboxModeDenial {
            requested: CodexSandboxMode::DangerFullAccess,
            allowed: vec![CodexSandboxMode::ReadOnly],
        })
    );
    assert_eq!(
        SandboxModeDenial::parse(
            "invalid value for `sandbox_mode`: `ExternalSandbox` is not in the allowed set \
             [ReadOnly, WorkspaceWrite] (set by MDM com.openai.codex:requirements_toml_base64)"
        ),
        Some(SandboxModeDenial {
            requested: CodexSandboxMode::ExternalSandbox,
            allowed: vec![CodexSandboxMode::ReadOnly, CodexSandboxMode::WorkspaceWrite],
        })
    );
}

#[test]
fn rejects_anything_but_the_exact_shape() {
    for details in [
        // An unknown mode name, requested or allowed.
        "invalid value for `sandbox_mode`: `Sandboxed` is not in the allowed set [ReadOnly] (set by x)",
        "invalid value for `sandbox_mode`: `WorkspaceWrite` is not in the allowed set [ReadOnly, Future] (set by x)",
        // Another constrained field.
        "invalid value for `approval_policy`: `Never` is not in the allowed set [OnRequest] (set by x)",
        // A malformed list.
        "invalid value for `sandbox_mode`: `WorkspaceWrite` is not in the allowed set [ReadOnly,,DangerFullAccess] (set by x)",
        // No source, or trailing text.
        "invalid value for `sandbox_mode`: `WorkspaceWrite` is not in the allowed set [ReadOnly]",
        "invalid value for `sandbox_mode`: `WorkspaceWrite` is not in the allowed set [ReadOnly] (set by x) and more",
        // The phrase inside another word.
        "xinvalid value for `sandbox_mode`: `WorkspaceWrite` is not in the allowed set [ReadOnly] (set by x)",
        "",
    ] {
        assert_eq!(SandboxModeDenial::parse(details), None, "{details}");
    }
}

#[test]
fn rewrites_the_denial_into_a_notice_without_the_details() {
    let mut message = prompt_error(-32603, json!({"details": DENIAL}));

    let denial = explain_denial(&mut message).expect("the denial is recognized");

    assert_eq!(denial.requested, CodexSandboxMode::WorkspaceWrite);
    assert_eq!(
        message,
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "error": {
                "code": -32603,
                "message": "Codex's sandbox policy on this machine does not allow workspace-write",
                "data": {
                    "kind": "sandbox_mode_not_allowed",
                    "title": "Codex's policy on this machine blocked this session",
                    "body": "Ask whoever manages this machine's Codex policy to allow workspace-write. \
                             The policy allows only: read-only, danger-full-access. Codex stopped before \
                             the message reached the model, so sending it again fails the same way until \
                             the policy changes.",
                    "link": null,
                },
            },
        })
    );
    let text = message.to_string();
    assert!(!text.contains("/etc/codex"), "{text}");
    assert!(!text.contains("details"), "{text}");
    assert!(
        FailureNotice::from_error_data(message["error"].get("data")).is_some(),
        "the fold reads it back as a notice"
    );
}

#[test]
fn an_empty_allowed_set_says_none() {
    let mut message = prompt_error(
        -32603,
        json!({"details": "invalid value for `sandbox_mode`: `ReadOnly` is not in the allowed set [] (set by x)"}),
    );

    explain_denial(&mut message).expect("the denial is recognized");

    let body = message["error"]["data"]["body"].as_str().expect("a body");
    assert!(body.contains("The policy allows only: none."), "{body}");
}

#[test]
fn leaves_every_other_message_unchanged() {
    for original in [
        // Another internal error.
        prompt_error(-32603, json!({"details": "model provider unavailable"})),
        // The same text under another code.
        prompt_error(-32602, json!({"details": DENIAL})),
        // The text somewhere other than `data.details`.
        json!({"jsonrpc": "2.0", "id": 7, "error": {"code": -32603, "message": DENIAL}}),
        prompt_error(-32603, json!(DENIAL)),
        // An error without data, and a success.
        json!({"jsonrpc": "2.0", "id": 7, "error": {"code": -32603, "message": "Internal error"}}),
        json!({"jsonrpc": "2.0", "id": 7, "result": {"stopReason": "end_turn"}}),
        // A notification quoting it.
        json!({"jsonrpc": "2.0", "method": "session/update", "params": {"details": DENIAL}}),
    ] {
        let mut message = original.clone();
        assert_eq!(explain_denial(&mut message), None, "{original}");
        assert_eq!(message, original);
    }
}

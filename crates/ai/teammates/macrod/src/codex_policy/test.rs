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
            restriction: PolicyRestriction::AllowedModes(vec![
                CodexSandboxMode::ReadOnly,
                CodexSandboxMode::DangerFullAccess
            ]),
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
            restriction: PolicyRestriction::AllowedModes(vec![CodexSandboxMode::ReadOnly]),
        })
    );
    assert_eq!(
        SandboxModeDenial::parse(
            "invalid value for `sandbox_mode`: `ExternalSandbox` is not in the allowed set \
             [ReadOnly, WorkspaceWrite] (set by MDM com.openai.codex:requirements_toml_base64)"
        ),
        Some(SandboxModeDenial {
            requested: CodexSandboxMode::ExternalSandbox,
            restriction: PolicyRestriction::AllowedModes(vec![
                CodexSandboxMode::ReadOnly,
                CodexSandboxMode::WorkspaceWrite
            ]),
        })
    );
}

/// Codex's other wrappings: the permission-profile fallback warning on
/// codex-acp main, and an enterprise source whose name holds parentheses.
#[test]
fn parses_codex_wrappings_and_nested_sources() {
    assert_eq!(
        SandboxModeDenial::parse(
            "invalid thread settings override: Configured value for `permission_profile` is \
             disallowed by requirements; falling back to required value ReadOnly. Details: \
             invalid value for `sandbox_mode`: `WorkspaceWrite` is not in the allowed set \
             [ReadOnly] (set by /etc/codex/requirements.toml)"
        ),
        Some(SandboxModeDenial {
            requested: CodexSandboxMode::WorkspaceWrite,
            restriction: PolicyRestriction::AllowedModes(vec![CodexSandboxMode::ReadOnly]),
        })
    );
    assert_eq!(
        SandboxModeDenial::parse(
            "invalid value for `sandbox_mode`: `WorkspaceWrite` is not in the allowed set \
             [ReadOnly] (set by enterprise-managed requirements Example Corp (team-1))"
        ),
        Some(SandboxModeDenial {
            requested: CodexSandboxMode::WorkspaceWrite,
            restriction: PolicyRestriction::AllowedModes(vec![CodexSandboxMode::ReadOnly]),
        })
    );
}

#[test]
fn parses_the_file_read_denial_check() {
    assert_eq!(
        SandboxModeDenial::parse(
            "invalid value for `sandbox_mode`: `DangerFullAccess` is not in the allowed set \
             [read-only, workspace-write] (set by /etc/codex/requirements.toml)"
        ),
        Some(SandboxModeDenial {
            requested: CodexSandboxMode::DangerFullAccess,
            restriction: PolicyRestriction::FileReadDenials,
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
        // A malformed list, or a spelling Codex never writes.
        "invalid value for `sandbox_mode`: `WorkspaceWrite` is not in the allowed set [read-only] (set by x)",
        "invalid value for `sandbox_mode`: `DangerFullAccess` is not in the allowed set [workspace-write, read-only] (set by x)",
        "invalid value for `sandbox_mode`: `WorkspaceWrite` is not in the allowed set [read-Only] (set by x)",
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

/// The rewritten error: its code and id kept, its notice read back as the
/// fold reads it, and nothing of Codex's own text left in it.
fn explained(details: &str) -> (Value, FailureNotice) {
    let mut message = prompt_error(-32603, json!({"details": details}));
    explain_denial(&mut message).expect("the denial is recognized");
    assert_eq!(message["id"], 7);
    assert_eq!(message["error"]["code"], -32603);
    let text = message.to_string();
    assert!(!text.contains("set by"), "{text}");
    assert!(!text.contains("details"), "{text}");
    let notice = FailureNotice::from_error_data(message["error"].get("data"))
        .expect("the fold reads it back as a notice");
    assert_eq!(notice.kind, FailureNoticeKind::SandboxModeNotAllowed);
    (message, notice)
}

#[test]
fn a_refused_confined_mode_asks_for_it_to_be_allowed() {
    let (message, notice) = explained(DENIAL);

    let error_message = message["error"]["message"].as_str().expect("a message");
    assert!(error_message.contains("workspace-write"), "{error_message}");
    assert!(
        notice.body.starts_with(
            "Ask whoever manages this machine's Codex policy to allow workspace-write."
        ),
        "{}",
        notice.body
    );
    assert!(
        notice
            .body
            .contains("The policy allows only: read-only, danger-full-access."),
        "{}",
        notice.body
    );
}

#[test]
fn a_refused_unconfined_mode_never_asks_to_loosen_the_policy() {
    let (_, notice) = explained(
        "invalid value for `sandbox_mode`: `DangerFullAccess` is not in the allowed set \
         [ReadOnly, WorkspaceWrite] (set by /etc/codex/requirements.toml)",
    );

    assert!(!notice.body.contains("Ask whoever"), "{}", notice.body);
    assert!(
        notice
            .body
            .contains("Start the agent in a mode the policy allows."),
        "{}",
        notice.body
    );
    assert!(
        notice
            .body
            .contains("The policy allows only: read-only, workspace-write."),
        "{}",
        notice.body
    );
}

/// The file-read denial check's set is fixed, not the policy's allowed set,
/// so the notice names the restriction instead of listing it as allowed.
#[test]
fn a_file_read_denial_never_claims_an_allowed_set() {
    let (message, notice) = explained(
        "invalid value for `sandbox_mode`: `DangerFullAccess` is not in the allowed set \
         [read-only, workspace-write] (set by /etc/codex/requirements.toml)",
    );

    let error_message = message["error"]["message"].as_str().expect("a message");
    assert!(
        error_message.contains("file-read policy"),
        "{error_message}"
    );
    assert!(!notice.body.contains("Ask whoever"), "{}", notice.body);
    assert!(!notice.body.contains("allows only"), "{}", notice.body);
    assert!(
        notice.body.contains("restricts which files Codex may read"),
        "{}",
        notice.body
    );
    assert!(
        notice
            .body
            .contains("Start the agent in a mode the policy allows."),
        "{}",
        notice.body
    );
}

#[test]
fn an_empty_allowed_set_says_none() {
    let (_, notice) = explained(
        "invalid value for `sandbox_mode`: `ReadOnly` is not in the allowed set [] (set by x)",
    );

    assert!(
        notice.body.contains("The policy allows only: none."),
        "{}",
        notice.body
    );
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

//! Golden terminal-screen, transcript JSONL, and sandbox-policy tests for
//! [`HarnessAdapter`] implementations.

use std::path::{Path, PathBuf};

use agent_client_protocol::schema::v1::StopReason;
use agent_fold_core::transcript::LogEvent;
use serde_json::{Value, json};

use super::*;
use crate::domain::{
    HarnessKind, LogicalKey, ModelSlug, NativeSessionId, ReasoningEffort, ScreenSnapshot,
};
use crate::permission::{ALLOW, ALWAYS, PermissionPlan, REJECT, apply_tool_track_action};
use crate::policy::rewrite_acp_error;

const CLAUDE_BASH: &str = include_str!("fixtures/screens/claude_bash_permission.txt");
const CLAUDE_EDIT: &str = include_str!("fixtures/screens/claude_edit_permission.txt");
const CLAUDE_EXIT: &str = include_str!("fixtures/screens/claude_exit_confirm.txt");
const CLAUDE_NON_PERM: &str = include_str!("fixtures/screens/claude_non_permission_select.txt");
const CLAUDE_MODEL_OK: &str = include_str!("fixtures/screens/claude_model_confirmed.txt");
const CLAUDE_MODEL_STALE: &str = include_str!("fixtures/screens/claude_model_stale_scrollback.txt");

const CODEX_RUN: &str = include_str!("fixtures/screens/codex_run_permission.txt");
const CODEX_RUN_REMEMBER: &str = include_str!("fixtures/screens/codex_run_rememberable.txt");
const CODEX_WRAPPED_ALWAYS: &str = include_str!("fixtures/screens/codex_wrapped_always.txt");
const CODEX_EDIT: &str = include_str!("fixtures/screens/codex_edit_permission.txt");
const CODEX_REASON: &str = include_str!("fixtures/screens/codex_reason_permission.txt");
const CODEX_MODEL_PICKER: &str = include_str!("fixtures/screens/codex_model_picker.txt");
const CODEX_EFFORT_PICKER: &str = include_str!("fixtures/screens/codex_effort_picker.txt");
const CODEX_ADVANCED_EFFORT: &str = include_str!("fixtures/screens/codex_advanced_effort.txt");
const CODEX_FOOTER_BEFORE: &str = include_str!("fixtures/screens/codex_footer_before.txt");
const CODEX_FOOTER_AFTER: &str = include_str!("fixtures/screens/codex_footer_after.txt");

const CLAUDE_JSONL: &str = include_str!("fixtures/transcripts/claude_session.jsonl");
const CODEX_JSONL: &str = include_str!("fixtures/transcripts/codex_rollout.jsonl");
const CODEX_SANDBOX_DENIALS: &str = include_str!("fixtures/transcripts/codex_sandbox_denial.json");

#[test]
fn claude_golden_permission_exit_and_non_permission_screens() {
    let claude = adapter_for(HarnessKind::ClaudeCode);

    // Bash permission with native always choice #2.
    let bash_tool = OpenTool {
        id: "toolu_1".to_owned(),
        title: "Run cargo test".to_owned(),
        name: Some("Bash".to_owned()),
    };
    let DialogRecognition::Permission(dialog) =
        claude.classify_dialog(&ScreenSnapshot::new(CLAUDE_BASH), Some(&bash_tool))
    else {
        panic!("expected Claude bash permission recognition");
    };
    assert_eq!(dialog.approve_key, LogicalKey::Number(1));
    assert_eq!(dialog.reject_key, LogicalKey::Esc);
    assert_eq!(
        dialog.native_always.as_ref().map(|a| a.key),
        Some(LogicalKey::Number(2))
    );
    let plan = PermissionPlan::build(&dialog, Some(&bash_tool), "fallback".to_owned());
    assert_eq!(plan.title, "Run cargo test");
    assert_eq!(
        plan.clone().resolve_choice(Some(ALWAYS)),
        Some((LogicalKey::Number(2), None))
    );
    assert_eq!(
        plan.clone().resolve_choice(Some(ALLOW)),
        Some((LogicalKey::Number(1), None))
    );
    assert_eq!(
        plan.resolve_choice(Some(REJECT)),
        Some((LogicalKey::Esc, None))
    );

    // Edit permission with native allow-all choice #2.
    let DialogRecognition::Permission(edit_dialog) =
        claude.classify_dialog(&ScreenSnapshot::new(CLAUDE_EDIT), None)
    else {
        panic!("expected Claude edit permission recognition");
    };
    assert_eq!(
        edit_dialog.native_always.as_ref().map(|a| a.key),
        Some(LogicalKey::Number(2))
    );

    // Exit confirmation dismisses with Esc ("Stay").
    assert_eq!(
        claude.classify_dialog(&ScreenSnapshot::new(CLAUDE_EXIT), None),
        DialogRecognition::ExitConfirmation {
            dismiss_key: LogicalKey::Esc
        }
    );

    // Non-permission select MUST remain unrecognized.
    assert_eq!(
        claude.classify_dialog(&ScreenSnapshot::new(CLAUDE_NON_PERM), None),
        DialogRecognition::Unrecognized
    );
}

#[test]
fn codex_golden_permission_screens_and_standing_scope_fallback() {
    let codex = adapter_for(HarnessKind::Codex);

    // Run permission without native always -> falls back to standing scope.
    let DialogRecognition::Permission(run_dialog) =
        codex.classify_dialog(&ScreenSnapshot::new(CODEX_RUN), None)
    else {
        panic!("expected Codex run permission");
    };
    assert_eq!(run_dialog.approve_key, LogicalKey::Char('y'));
    assert_eq!(run_dialog.reject_key, LogicalKey::Esc);
    assert_eq!(run_dialog.title, "Run cargo test -p macrod_cli");
    assert!(run_dialog.native_always.is_none());
    assert_eq!(
        run_dialog.standing_scope,
        Some(StandingScope {
            key: "cargo test -p macrod_cli".to_owned(),
            display: "`cargo test -p macrod_cli`".to_owned(),
        })
    );
    let plan = PermissionPlan::build(&run_dialog, None, "p1".to_owned());
    assert_eq!(
        plan.resolve_choice(Some(ALWAYS)),
        Some((
            LogicalKey::Char('y'),
            Some("cargo test -p macrod_cli".to_owned())
        ))
    );

    // Rememberable run permission extracts `(p)` native shortcut.
    let DialogRecognition::Permission(remember_dialog) =
        codex.classify_dialog(&ScreenSnapshot::new(CODEX_RUN_REMEMBER), None)
    else {
        panic!("expected Codex rememberable permission");
    };
    assert_eq!(
        remember_dialog.native_always.as_ref().map(|a| a.key),
        Some(LogicalKey::Char('p'))
    );

    // Wrapped line missing `(p)` on the numbered line falls back to StandingScope.
    let DialogRecognition::Permission(wrapped_dialog) =
        codex.classify_dialog(&ScreenSnapshot::new(CODEX_WRAPPED_ALWAYS), None)
    else {
        panic!("expected Codex wrapped permission");
    };
    assert!(wrapped_dialog.native_always.is_none());
    assert!(wrapped_dialog.standing_scope.is_some());

    // Edit and reason-only titles.
    let DialogRecognition::Permission(edit_dialog) =
        codex.classify_dialog(&ScreenSnapshot::new(CODEX_EDIT), None)
    else {
        panic!("expected Codex edit permission");
    };
    assert_eq!(edit_dialog.title, "Edit files");

    let DialogRecognition::Permission(reason_dialog) =
        codex.classify_dialog(&ScreenSnapshot::new(CODEX_REASON), None)
    else {
        panic!("expected Codex reason permission");
    };
    assert_eq!(reason_dialog.title, "Fetch crate index metadata");
}

#[test]
fn codex_golden_model_effort_picker_and_footer_state_machine() {
    let codex = adapter_for(HarnessKind::Codex);
    let sol = ModelSlug::try_new("gpt-6-sol").unwrap();
    let astra = ModelSlug::try_new("gpt-6-astra").unwrap();

    // Model picker chooses item 2 -> transitions to Effort stage.
    assert_eq!(
        codex.next_picker_step(
            PickerStage::Model,
            &sol,
            None,
            &ScreenSnapshot::new(CODEX_MODEL_PICKER)
        ),
        Some((LogicalKey::Number(2), PickerStage::Effort))
    );

    // Model-only selection on Effort screen presses Enter -> Confirmation.
    assert_eq!(
        codex.next_picker_step(
            PickerStage::Effort,
            &sol,
            None,
            &ScreenSnapshot::new(CODEX_EFFORT_PICKER)
        ),
        Some((LogicalKey::Enter, PickerStage::Confirmation))
    );

    // Explicit `high` effort presses 3 -> Confirmation.
    assert_eq!(
        codex.next_picker_step(
            PickerStage::Effort,
            &sol,
            Some(ReasoningEffort::High),
            &ScreenSnapshot::new(CODEX_EFFORT_PICKER)
        ),
        Some((LogicalKey::Number(3), PickerStage::Confirmation))
    );

    // `ultra` enters More reasoning… (5) -> AdvancedEffort, then chooses 2 -> Confirmation.
    assert_eq!(
        codex.next_picker_step(
            PickerStage::Effort,
            &sol,
            Some(ReasoningEffort::Ultra),
            &ScreenSnapshot::new(CODEX_EFFORT_PICKER)
        ),
        Some((LogicalKey::Number(5), PickerStage::AdvancedEffort))
    );
    assert_eq!(
        codex.next_picker_step(
            PickerStage::AdvancedEffort,
            &sol,
            Some(ReasoningEffort::Ultra),
            &ScreenSnapshot::new(CODEX_ADVANCED_EFFORT)
        ),
        Some((LogicalKey::Number(2), PickerStage::Confirmation))
    );

    // Footer parsing & model change confirmation.
    let before = ScreenSnapshot::new(CODEX_FOOTER_BEFORE);
    let after = ScreenSnapshot::new(CODEX_FOOTER_AFTER);
    assert_eq!(
        codex.parse_status_footer(&before),
        Some(FooterSettings {
            model: astra,
            effort: Some(EffortSetting::Default),
        })
    );
    assert_eq!(
        codex.parse_status_footer(&after),
        Some(FooterSettings {
            model: sol.clone(),
            effort: Some(EffortSetting::Level(ReasoningEffort::Medium)),
        })
    );
    assert!(codex.confirm_model_change(&sol, &before, &after));
    assert!(!codex.confirm_model_change(&sol, &before, &before));
}

#[test]
fn claude_model_confirmation_rejects_stale_scrollback() {
    let claude = adapter_for(HarnessKind::ClaudeCode);
    let sonnet = ModelSlug::try_new("sonnet").unwrap();
    let empty_before = ScreenSnapshot::new("> \n");
    let confirmed = ScreenSnapshot::new(CLAUDE_MODEL_OK);
    let stale_after = ScreenSnapshot::new(CLAUDE_MODEL_STALE);

    assert!(claude.confirm_model_change(&sonnet, &empty_before, &confirmed));
    // Identical `Set model to sonnet (claude-sonnet-4-6)` already present in `before` -> rejected!
    assert!(!claude.confirm_model_change(&sonnet, &confirmed, &stale_after));
}

#[test]
fn golden_transcript_folding_and_tool_tracking_for_claude_and_codex() {
    // Claude multi-turn + open tool tracking.
    let claude = adapter_for(HarnessKind::ClaudeCode);
    let mut claude_fold = claude.new_transcript_fold();
    assert!(claude_fold.supports_native_jsonl());
    let mut open_tool = None;
    let mut saw_tool_opened = false;
    let mut saw_tool_closed = false;
    let mut saw_turn_end = false;
    for line in CLAUDE_JSONL.lines() {
        for event in claude_fold.feed_line(line) {
            match event {
                LogEvent::Update(update) => {
                    apply_tool_track_action(claude, &mut open_tool, &update);
                    if open_tool
                        .as_ref()
                        .is_some_and(|t| t.id == "toolu_01" && t.name.as_deref() == Some("Write"))
                    {
                        saw_tool_opened = true;
                    } else if saw_tool_opened && open_tool.is_none() {
                        saw_tool_closed = true;
                    }
                }
                LogEvent::TurnEnded(StopReason::EndTurn) => saw_turn_end = true,
                _ => {}
            }
        }
    }
    assert!(saw_tool_opened);
    assert!(saw_tool_closed);
    assert!(saw_turn_end);

    // Codex rollout with session_meta cwd, model change, command, and task_complete.
    let codex = adapter_for(HarnessKind::Codex);
    let first_line = CODEX_JSONL.lines().next().unwrap();
    assert_eq!(
        codex.parse_transcript_cwd(first_line),
        Some(PathBuf::from("/work/repo"))
    );
    let mut codex_fold = codex.new_transcript_fold();
    let mut saw_model = false;
    let mut saw_codex_end = false;
    for line in CODEX_JSONL.lines() {
        for event in codex_fold.feed_line(line) {
            match event {
                LogEvent::ModelChanged(model) if model == "gpt-5.6" => saw_model = true,
                LogEvent::TurnEnded(StopReason::EndTurn) => saw_codex_end = true,
                _ => {}
            }
        }
    }
    assert!(saw_model);
    assert!(saw_codex_end);
}

#[test]
fn golden_codex_sandbox_denials_strip_all_local_policy_paths() {
    let cases: Value = serde_json::from_str(CODEX_SANDBOX_DENIALS).unwrap();

    for (name, expected_mode, forbidden_path) in [
        (
            "confined_denied",
            "workspace-write",
            "/etc/codex/requirements.toml",
        ),
        (
            "unconfined_denied",
            "danger-full-access",
            "/Library/Managed Preferences/codex.plist",
        ),
        (
            "file_read_denials",
            "danger-full-access",
            "/opt/corp/secret-policy.toml",
        ),
        (
            "empty_allowed_set",
            "read-only",
            "/private/var/root/policy.toml",
        ),
    ] {
        let mut frame = cases[name].clone();
        let notice = rewrite_acp_error(&mut frame)
            .unwrap_or_else(|| panic!("expected rewrite for case {name}"));
        assert_eq!(notice.requested_mode, expected_mode);
        let serialized = frame.to_string();
        assert!(
            !serialized.contains(forbidden_path),
            "case {name} leaked local policy path {forbidden_path}: {serialized}"
        );
        assert!(
            !serialized.contains("set by"),
            "case {name} leaked policy provenance: {serialized}"
        );
        assert_eq!(frame["error"]["code"], json!(-32603));
        assert_eq!(
            frame["error"]["data"]["kind"],
            json!("sandbox_mode_not_allowed")
        );
    }

    // Unrelated internal error passes through untouched.
    let mut unrelated = cases["unrelated_internal_error"].clone();
    let before = unrelated.clone();
    assert!(rewrite_acp_error(&mut unrelated).is_none());
    assert_eq!(unrelated, before);
}

#[test]
fn transcript_search_plans_and_push_only_adapters() {
    let claude = adapter_for(HarnessKind::ClaudeCode);
    let native_id = NativeSessionId::try_new("sess-123").unwrap();
    assert_eq!(
        claude.transcript_search_plan(
            Path::new("/home/u"),
            Path::new("/work/app"),
            Some(&native_id)
        ),
        TranscriptSearchPlan::ExactThenScan {
            preferred: PathBuf::from("/home/u/.claude/projects/-work-app/sess-123.jsonl"),
            scan_root: PathBuf::from("/home/u/.claude/projects"),
            filename: "sess-123.jsonl".to_owned(),
        }
    );

    for kind in [
        HarnessKind::OpenCode,
        HarnessKind::Cursor,
        HarnessKind::Windsurf,
        HarnessKind::Antigravity,
        HarnessKind::GeminiCli,
        HarnessKind::Generic,
    ] {
        let adapter = adapter_for(kind);
        assert_eq!(adapter.kind(), kind);
        assert!(!adapter.new_transcript_fold().supports_native_jsonl());
        assert_eq!(
            adapter.transcript_search_plan(
                Path::new("/home/u"),
                Path::new("/work"),
                Some(&native_id)
            ),
            TranscriptSearchPlan::None
        );
        assert_eq!(
            adapter.classify_dialog(&ScreenSnapshot::new(CLAUDE_BASH), None),
            DialogRecognition::Unrecognized
        );
    }
}

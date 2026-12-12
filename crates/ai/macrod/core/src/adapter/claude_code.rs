//! Cohesive zero-I/O [`HarnessAdapter`] implementation for Claude Code.

use std::path::{Path, PathBuf};

use agent_fold_core::transcript::{Fold as _, LogEvent};
use claude_fold::ClaudeLog;
use serde_json::Value;

use super::{
    DialogRecognition, EffortCommand, FooterSettings, HarnessAdapter, ModelEffortPreset,
    ModelOption, NativeAlwaysChoice, NativeLaunchPlan, NativeLaunchSpec, OpenTool,
    PermissionDialog, PickerStage, PolicyDenialNotice, SlashCommandSpec, StandingScope,
    ToolTrackAction, TranscriptFold, TranscriptSearchPlan,
};
use crate::domain::{
    DEFAULT_MODEL_SLUG, HarnessKind, LogicalKey, ModelSlug, NativeSessionId, ReasoningEffort,
    ScreenSnapshot,
};

const CLAUDE_MODELS: &[(&str, &str)] = &[
    (DEFAULT_MODEL_SLUG, "Default (Claude Code's choice)"),
    ("opus", "Opus"),
    ("sonnet", "Sonnet"),
    ("haiku", "Haiku"),
];

/// Static zero-I/O adapter for Claude Code.
pub struct ClaudeCodeAdapter;

pub static CLAUDE_CODE_ADAPTER: ClaudeCodeAdapter = ClaudeCodeAdapter;

struct ClaudeTranscriptFold(ClaudeLog);

impl TranscriptFold for ClaudeTranscriptFold {
    fn feed_line(&mut self, line: &str) -> Vec<LogEvent> {
        self.0.entry(line)
    }

    fn supports_native_jsonl(&self) -> bool {
        true
    }
}

/// Encode a workspace path the way Claude Code names directories under
/// `~/.claude/projects/<encoded>/`.
#[must_use]
pub fn encode_claude_project_path(cwd: &Path) -> String {
    cwd.to_string_lossy()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                ch
            } else {
                '-'
            }
        })
        .collect()
}

fn claude_native_always(screen: &ScreenSnapshot) -> Option<NativeAlwaysChoice> {
    screen.as_str().lines().find_map(|line| {
        let (_, number, name, _shortcut) = lazy_regex::regex_captures!(
            r"^\s*[›❯>]?\s*(\d+)\. (Yes, (?:and don't ask again|allow all).*?)(?: \(([^()]+)\))?\s*$",
            line
        )?;
        let digit = number.parse::<u8>().ok()?;
        Some(NativeAlwaysChoice {
            key: LogicalKey::Number(digit),
            label: name.to_owned(),
        })
    })
}

fn is_exit_confirmation(screen: &ScreenSnapshot) -> bool {
    let text = screen.as_str();
    text.contains("Exit and stop tasks") && text.contains("Stay") && text.contains("Esc to cancel")
}

impl HarnessAdapter for ClaudeCodeAdapter {
    fn kind(&self) -> HarnessKind {
        HarnessKind::ClaudeCode
    }

    fn display_name(&self) -> &'static str {
        "Claude Code"
    }

    fn herdr_kind(&self) -> Option<&'static str> {
        Some("claude")
    }

    fn reports_osc_status(&self) -> bool {
        true
    }

    fn exit_command(&self) -> &'static str {
        "/exit"
    }

    fn new_transcript_fold(&self) -> Box<dyn TranscriptFold> {
        Box::new(ClaudeTranscriptFold(ClaudeLog::default()))
    }

    fn transcript_search_plan(
        &self,
        home: &Path,
        cwd: &Path,
        native_id: Option<&NativeSessionId>,
    ) -> TranscriptSearchPlan {
        let Some(id) = native_id else {
            return TranscriptSearchPlan::None;
        };
        let filename = format!("{id}.jsonl");
        let scan_root = home.join(".claude").join("projects");
        let preferred = scan_root
            .join(encode_claude_project_path(cwd))
            .join(&filename);
        TranscriptSearchPlan::ExactThenScan {
            preferred,
            scan_root,
            filename,
        }
    }

    fn parse_transcript_cwd(&self, _first_line: &str) -> Option<PathBuf> {
        None
    }

    fn classify_dialog(
        &self,
        screen: &ScreenSnapshot,
        open_tool: Option<&OpenTool>,
    ) -> DialogRecognition {
        if is_exit_confirmation(screen) {
            return DialogRecognition::ExitConfirmation {
                dismiss_key: LogicalKey::Esc,
            };
        }
        let text = screen.as_str();
        if !(text.contains("Do you want to proceed?") && text.contains("1. Yes")) {
            return DialogRecognition::Unrecognized;
        }
        let native_always = claude_native_always(screen);
        let standing_scope =
            open_tool
                .and_then(|tool| tool.name.clone())
                .map(|name| StandingScope {
                    key: name.clone(),
                    display: name,
                });
        DialogRecognition::Permission(PermissionDialog {
            title: "Claude Code is asking for permission".to_owned(),
            approve_key: LogicalKey::Number(1),
            reject_key: LogicalKey::Esc,
            native_always,
            standing_scope,
        })
    }

    fn track_open_tool(&self, update: &Value) -> ToolTrackAction {
        let Some(id) = update.get("toolCallId").and_then(Value::as_str) else {
            return ToolTrackAction::None;
        };
        match update.get("sessionUpdate").and_then(Value::as_str) {
            Some("tool_call") => ToolTrackAction::Opened(OpenTool {
                id: id.to_owned(),
                title: update
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                name: update
                    .pointer("/_meta/claudeCode/toolName")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            }),
            Some("tool_call_update") => ToolTrackAction::Closed { id: id.to_owned() },
            _ => ToolTrackAction::None,
        }
    }

    fn rewrite_acp_error(&self, _message: &mut Value) -> Option<PolicyDenialNotice> {
        None
    }

    fn default_models(&self) -> &'static [(&'static str, &'static str)] {
        CLAUDE_MODELS
    }

    fn parse_models_cache(&self, _raw_json: &str) -> Option<Vec<ModelOption>> {
        None
    }

    fn parse_model_effort_preset(
        &self,
        _raw_json: &str,
        _model: &ModelSlug,
    ) -> Option<ModelEffortPreset> {
        None
    }

    fn models_cache_relative_path(&self) -> Option<&'static str> {
        None
    }

    fn supports_effort_config(&self) -> bool {
        false
    }

    fn available_commands(&self) -> Vec<SlashCommandSpec> {
        // Do not advertise /resume, /new, or /fork: changing the native
        // session identity would detach it from Macro's saved session.
        vec![
            SlashCommandSpec {
                name: "compact",
                description: "Compact the native session's context",
                input_hint: None,
            },
            SlashCommandSpec {
                name: "init",
                description: "Create repository instructions with the native agent",
                input_hint: None,
            },
            SlashCommandSpec {
                name: "fast",
                description: "Set Claude fast mode; without an argument, opens its controls in Herdr",
                input_hint: Some("on|off (optional)"),
            },
            SlashCommandSpec {
                name: "effort",
                description: "Set Claude's reasoning effort or view its current level in Herdr",
                input_hint: Some("low|medium|high|xhigh|max|auto|status (optional)"),
            },
        ]
    }

    fn is_native_control_command(&self, text: &str) -> bool {
        let text = text.trim();
        if text.contains(['\n', '\r']) {
            return false;
        }
        let mut words = text.split_whitespace();
        let Some(command) = words.next() else {
            return false;
        };
        let argument = words.next();
        if words.next().is_some() {
            return false;
        }
        match command {
            "/fast" => matches!(argument, None | Some("on" | "off")),
            "/effort" => matches!(
                argument,
                None | Some("low" | "medium" | "high" | "xhigh" | "max" | "auto" | "status")
            ),
            _ => false,
        }
    }

    fn parse_effort_command(&self, _text: &str) -> Option<Result<EffortCommand, &'static str>> {
        None
    }

    fn model_switch_prompt(&self, model: &ModelSlug) -> Option<String> {
        Some(format!("/model {model}"))
    }

    fn parse_status_footer(&self, _screen: &ScreenSnapshot) -> Option<FooterSettings> {
        None
    }

    fn next_picker_step(
        &self,
        _stage: PickerStage,
        _model: &ModelSlug,
        _effort: Option<ReasoningEffort>,
        _screen: &ScreenSnapshot,
    ) -> Option<(LogicalKey, PickerStage)> {
        None
    }

    fn confirm_model_change(
        &self,
        model: &ModelSlug,
        before: &ScreenSnapshot,
        after: &ScreenSnapshot,
    ) -> bool {
        // Old scrollback is not confirmation. Require a new native result
        // line; ambiguous/repeated screens stay unconfirmed.
        let result = |text: &str| {
            text.lines().rev().find_map(|line| {
                let line = line.trim().trim_start_matches('⎿').trim();
                line.strip_prefix("Set model to ").map(str::to_owned)
            })
        };
        let Some(selected) = result(after.as_str()) else {
            return false;
        };
        if result(before.as_str()).as_deref() == Some(&selected) {
            return false;
        }
        let selected = selected.split(['(', ' ']).next().unwrap_or("");
        let model_str = model.as_str();
        selected.eq_ignore_ascii_case(model_str)
            || selected.eq_ignore_ascii_case(model_str.strip_prefix("claude-").unwrap_or(model_str))
    }

    fn resume_args(&self, native_id: &NativeSessionId) -> Vec<String> {
        vec!["--resume".to_owned(), native_id.as_str().to_owned()]
    }

    fn build_launch_args(&self, spec: &NativeLaunchSpec<'_>) -> NativeLaunchPlan {
        let mut args = Vec::new();
        if let Some(native_id) = spec.resume_native_id {
            args.extend(self.resume_args(native_id));
        }
        if !spec.model.is_default_policy() && spec.resume_native_id.is_none() {
            args.extend(["--model".to_owned(), spec.model.as_str().to_owned()]);
        }
        if spec.resume_native_id.is_none() {
            args.extend(["--session-id".to_owned(), spec.session_id.to_owned()]);
        }
        if let Some(mode) = spec.permission_mode {
            args.extend(["--permission-mode".to_owned(), mode.to_owned()]);
        }
        if let Some(config_path) = spec.mcp_config_path {
            args.extend([
                "--mcp-config".to_owned(),
                config_path.to_string_lossy().into_owned(),
            ]);
        }
        args.extend(spec.extra_args.iter().cloned());
        NativeLaunchPlan {
            args,
            binds_session_id_as_native_id: true,
            uses_json_mcp_config: true,
            uses_codex_mcp_env: false,
        }
    }
}

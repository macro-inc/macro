//! Cohesive zero-I/O [`HarnessAdapter`] implementation for OpenAI Codex.
//!
//! Owns Codex's TUI permission scraping, model/effort picker state machine,
//! status footer parsing, rollout transcript discovery/folding, and sandbox
//! host-policy denial rewriting.

use std::path::{Path, PathBuf};

use agent_fold_core::transcript::{Fold as _, LogEvent};
use codex_fold::CodexLog;
use serde_json::Value;

use super::{
    DialogRecognition, EffortCommand, EffortSetting, FooterSettings, HarnessAdapter,
    ModelEffortPreset, ModelOption, NativeAlwaysChoice, NativeLaunchPlan, NativeLaunchSpec,
    OpenTool, PermissionDialog, PickerStage, PolicyDenialNotice, SlashCommandSpec, StandingScope,
    ToolTrackAction, TranscriptFold, TranscriptSearchPlan, clip_title,
};
use crate::domain::{
    DEFAULT_MODEL_SLUG, HarnessKind, LogicalKey, ModelSlug, NativeSessionId, ReasoningEffort,
    ScreenSnapshot,
};
use crate::policy;

const CODEX_MODELS: &[(&str, &str)] = &[
    (DEFAULT_MODEL_SLUG, "Default (Codex's choice)"),
    ("gpt-6-astra", "GPT-6 Astra"),
    ("gpt-5.6", "GPT-5.6"),
    ("gpt-5.5", "GPT-5.5"),
];

const PICKER_FOOTER: &str = "Press enter to confirm or esc to go back";

/// Static zero-I/O adapter for OpenAI Codex.
pub struct CodexAdapter;

pub static CODEX_ADAPTER: CodexAdapter = CodexAdapter;

struct CodexTranscriptFold(CodexLog);

impl TranscriptFold for CodexTranscriptFold {
    fn feed_line(&mut self, line: &str) -> Vec<LogEvent> {
        self.0.entry(line)
    }

    fn supports_native_jsonl(&self) -> bool {
        true
    }
}

fn codex_native_always(screen: &ScreenSnapshot) -> Option<NativeAlwaysChoice> {
    screen.as_str().lines().find_map(|line| {
        let (_, _number, name, shortcut) = lazy_regex::regex_captures!(
            r"^\s*[›❯>]?\s*(\d+)\. (Yes, (?:and don't ask again|allow all).*?)(?: \(([^()]+)\))?\s*$",
            line
        )?;
        let mut chars = shortcut.chars();
        let ch = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        Some(NativeAlwaysChoice {
            key: LogicalKey::Char(ch),
            label: name.to_owned(),
        })
    })
}

fn dialog_command(screen: &ScreenSnapshot) -> Option<&str> {
    let lines: Vec<&str> = screen.lines_trimmed().collect();
    let question = lines
        .iter()
        .rposition(|line| line.starts_with("Would you like to"))?;
    lines[question + 1..]
        .iter()
        .find_map(|line| line.strip_prefix("$ "))
}

fn permission_title(screen: &ScreenSnapshot) -> String {
    let lines: Vec<&str> = screen.lines_trimmed().collect();
    let asked = lines
        .iter()
        .rposition(|line| line.starts_with("Would you like to"))
        .map(|index| (lines[index], &lines[index + 1..]));
    if let Some((question, rest)) = asked {
        if let Some(command) = dialog_command(screen) {
            return format!("Run {}", clip_title(command));
        }
        if question.contains("edit") {
            return "Edit files".to_owned();
        }
        if let Some(reason) = rest.iter().find_map(|line| line.strip_prefix("Reason: ")) {
            return clip_title(reason);
        }
    }
    "Codex is asking for permission".to_owned()
}

fn picker_row(screen: &ScreenSnapshot, label: &str) -> Option<LogicalKey> {
    screen.as_str().lines().find_map(|line| {
        let (number, text) = line
            .trim()
            .trim_start_matches('›')
            .trim()
            .split_once(". ")?;
        if number.len() != 1 {
            return None;
        }
        let digit = number.parse::<u8>().ok()?;
        if !(1..=9).contains(&digit) {
            return None;
        }
        (text == label
            || text
                .strip_prefix(label)
                .is_some_and(|rest| rest.starts_with(' ')))
        .then_some(LogicalKey::Number(digit))
    })
}

fn model_picker_step(
    model: &ModelSlug,
    screen: &ScreenSnapshot,
) -> Option<(LogicalKey, PickerStage)> {
    let text = screen.as_str();
    if !text
        .lines()
        .any(|line| line.trim() == "Select Model and Effort")
        || !text.trim_end().ends_with(PICKER_FOOTER)
    {
        return None;
    }
    let section = text.split_once("Select Model and Effort")?.1;
    for line in section.lines() {
        let line = line.trim().trim_start_matches('›').trim();
        let Some((number, rest)) = line.split_once(". ") else {
            continue;
        };
        if number.len() == 1
            && let Ok(digit @ 1..=9) = number.parse::<u8>()
            && rest.split_whitespace().next() == Some(model.as_str())
        {
            return Some((LogicalKey::Number(digit), PickerStage::Effort));
        }
    }
    None
}

impl HarnessAdapter for CodexAdapter {
    fn kind(&self) -> HarnessKind {
        HarnessKind::Codex
    }

    fn display_name(&self) -> &'static str {
        "Codex"
    }

    fn herdr_kind(&self) -> Option<&'static str> {
        Some("codex")
    }

    fn reports_osc_status(&self) -> bool {
        false
    }

    fn exit_command(&self) -> &'static str {
        "/quit"
    }

    fn new_transcript_fold(&self) -> Box<dyn TranscriptFold> {
        Box::new(CodexTranscriptFold(CodexLog::default()))
    }

    fn transcript_search_plan(
        &self,
        home: &Path,
        _cwd: &Path,
        native_id: Option<&NativeSessionId>,
    ) -> TranscriptSearchPlan {
        TranscriptSearchPlan::RecursiveSuffixOrNewest {
            root: home.join(".codex").join("sessions"),
            prefix: "rollout-",
            required_suffix: native_id.map(|id| format!("-{id}.jsonl")),
            fallback_newest_in_cwd: true,
        }
    }

    fn parse_transcript_cwd(&self, first_line: &str) -> Option<PathBuf> {
        let meta: Value = serde_json::from_str(first_line).ok()?;
        (meta.get("type")?.as_str()? == "session_meta")
            .then(|| meta.pointer("/payload/cwd")?.as_str().map(PathBuf::from))
            .flatten()
    }

    fn classify_dialog(
        &self,
        screen: &ScreenSnapshot,
        _open_tool: Option<&OpenTool>,
    ) -> DialogRecognition {
        let text = screen.as_str();
        if !(text.contains("Would you like to") && text.contains("1. Yes, proceed (y)")) {
            return DialogRecognition::Unrecognized;
        }
        let native_always = codex_native_always(screen);
        let standing_scope = dialog_command(screen).map(|command| StandingScope {
            key: command.to_owned(),
            display: format!("`{}`", clip_title(command)),
        });
        DialogRecognition::Permission(PermissionDialog {
            title: permission_title(screen),
            approve_key: LogicalKey::Char('y'),
            reject_key: LogicalKey::Esc,
            native_always,
            standing_scope,
        })
    }

    fn track_open_tool(&self, _update: &Value) -> ToolTrackAction {
        // Codex logs a command only once it has run, so its transcript never
        // names the call an active permission dialog is asking about.
        ToolTrackAction::None
    }

    fn rewrite_acp_error(&self, message: &mut Value) -> Option<PolicyDenialNotice> {
        policy::explain_codex_denial(message).map(|denial| denial.to_policy_notice())
    }

    fn default_models(&self) -> &'static [(&'static str, &'static str)] {
        CODEX_MODELS
    }

    fn parse_models_cache(&self, raw_json: &str) -> Option<Vec<ModelOption>> {
        let cache: Value = serde_json::from_str(raw_json).ok()?;
        let models = cache.get("models")?.as_array()?;
        let choices: Vec<ModelOption> = models
            .iter()
            .filter_map(|model| {
                let id = model.get("slug")?.as_str()?;
                if ModelSlug::try_new(id).is_err()
                    || model.get("visibility").and_then(Value::as_str) == Some("hide")
                {
                    return None;
                }
                let display_name = model
                    .get("display_name")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .to_owned();
                Some(ModelOption {
                    id: id.to_owned(),
                    display_name,
                })
            })
            .collect();
        (!choices.is_empty()).then_some(choices)
    }

    fn parse_model_effort_preset(
        &self,
        raw_json: &str,
        model: &ModelSlug,
    ) -> Option<ModelEffortPreset> {
        let cache: Value = serde_json::from_str(raw_json).ok()?;
        let entry = cache
            .get("models")?
            .as_array()?
            .iter()
            .find(|entry| entry.get("slug").and_then(Value::as_str) == Some(model.as_str()))?;
        let supported_levels = entry
            .get("supported_reasoning_levels")
            .and_then(Value::as_array)
            .map(|levels| {
                levels
                    .iter()
                    .filter_map(|level| {
                        level
                            .get("effort")
                            .and_then(Value::as_str)
                            .and_then(|raw| ReasoningEffort::parse(raw).ok())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let default_level = entry
            .get("default_reasoning_level")
            .and_then(Value::as_str)
            .and_then(|raw| ReasoningEffort::parse(raw).ok());
        Some(ModelEffortPreset {
            supported_levels,
            default_level,
        })
    }

    fn models_cache_relative_path(&self) -> Option<&'static str> {
        Some(".codex/models_cache.json")
    }

    fn supports_effort_config(&self) -> bool {
        true
    }

    fn available_commands(&self) -> Vec<SlashCommandSpec> {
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
                description: "Toggle Codex's fast service tier when available for the current model",
                input_hint: None,
            },
            SlashCommandSpec {
                name: "ultrafast",
                description: "Toggle Codex's ultrafast service tier when available for the current model",
                input_hint: None,
            },
            SlashCommandSpec {
                name: "effort",
                description: "Show or change this session's Codex reasoning effort in Macro",
                input_hint: Some("low|medium|high|xhigh|max|ultra|default|status (optional)"),
            },
            SlashCommandSpec {
                name: "model",
                description: "Open Codex's model and reasoning effort picker in Herdr",
                input_hint: None,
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
        matches!(command, "/fast" | "/ultrafast" | "/model") && argument.is_none()
    }

    fn parse_effort_command(&self, text: &str) -> Option<Result<EffortCommand, &'static str>> {
        let text = text.trim();
        if text.contains(['\n', '\r']) {
            return None;
        }
        let mut words = text.split_whitespace();
        if words.next()? != "/effort" {
            return None;
        }
        let argument = words.next();
        if words.next().is_some() {
            return None;
        }
        Some(match argument {
            None | Some("status") => Ok(EffortCommand::Status),
            Some("default" | "auto") => Ok(EffortCommand::Change(EffortSetting::Default)),
            Some(value) => ReasoningEffort::parse(value)
                .map(|level| EffortCommand::Change(EffortSetting::Level(level)))
                .map_err(|_| "unknown effort; use /effort to see the session's choices"),
        })
    }

    fn model_switch_prompt(&self, _model: &ModelSlug) -> Option<String> {
        Some("/model".to_owned())
    }

    fn parse_status_footer(&self, screen: &ScreenSnapshot) -> Option<FooterSettings> {
        let (_, footer) = screen.as_str().rsplit_once(['›', '»'])?;
        footer.lines().skip(1).find_map(|line| {
            let (left, _) = line.trim().split_once('·')?;
            let mut words = left.split_whitespace();
            let model = ModelSlug::try_new(words.next()?).ok()?;
            let effort = EffortSetting::parse(words.next()?)?;
            Some(FooterSettings {
                model,
                effort: Some(effort),
            })
        })
    }

    fn next_picker_step(
        &self,
        stage: PickerStage,
        model: &ModelSlug,
        effort: Option<ReasoningEffort>,
        screen: &ScreenSnapshot,
    ) -> Option<(LogicalKey, PickerStage)> {
        if matches!(stage, PickerStage::Model) {
            return model_picker_step(model, screen);
        }
        let text = screen.as_str();
        if !text.trim_end().ends_with(PICKER_FOOTER) {
            return None;
        }
        let standard = text
            .lines()
            .any(|line| line.trim() == format!("Select Reasoning Level for {model}"));
        let Some(wanted_effort) = effort else {
            // Model-only selection: confirm the highlighted reasoning level
            // without accidentally entering a warning or "More reasoning" menu.
            if !matches!(stage, PickerStage::Effort) || !standard {
                return None;
            }
            let selected = text
                .lines()
                .find_map(|line| line.trim().strip_prefix('›'))?;
            let (_, level) = selected.trim().split_once(". ")?;
            let is_known_level = [
                ReasoningEffort::Low,
                ReasoningEffort::Medium,
                ReasoningEffort::High,
                ReasoningEffort::XHigh,
                ReasoningEffort::Max,
                ReasoningEffort::Ultra,
            ]
            .iter()
            .any(|known| {
                let name = known.display_name();
                level == name
                    || level
                        .strip_prefix(name)
                        .is_some_and(|rest| rest.starts_with(' '))
            });
            return is_known_level.then_some((LogicalKey::Enter, PickerStage::Confirmation));
        };

        let advanced = text.lines().any(|line| line.trim() == "Advanced Reasoning");
        let valid_stage = (matches!(stage, PickerStage::Effort) && standard)
            || (matches!(stage, PickerStage::AdvancedEffort) && advanced);
        if !valid_stage {
            return None;
        }
        if let Some(key) = picker_row(screen, wanted_effort.display_name()) {
            return Some((key, PickerStage::Confirmation));
        }
        if matches!(stage, PickerStage::Effort)
            && matches!(wanted_effort, ReasoningEffort::Max | ReasoningEffort::Ultra)
        {
            return picker_row(screen, "More reasoning…")
                .map(|key| (key, PickerStage::AdvancedEffort));
        }
        None
    }

    fn confirm_model_change(
        &self,
        model: &ModelSlug,
        _before: &ScreenSnapshot,
        after: &ScreenSnapshot,
    ) -> bool {
        self.parse_status_footer(after)
            .is_some_and(|footer| footer.model == *model)
    }

    fn resume_args(&self, native_id: &NativeSessionId) -> Vec<String> {
        vec!["resume".to_owned(), native_id.as_str().to_owned()]
    }

    fn build_launch_args(&self, spec: &NativeLaunchSpec<'_>) -> NativeLaunchPlan {
        let mut args = Vec::new();
        if let Some(native_id) = spec.resume_native_id {
            args.extend(self.resume_args(native_id));
        }
        if !spec.model.is_default_policy() && spec.resume_native_id.is_none() {
            args.extend(["--model".to_owned(), spec.model.as_str().to_owned()]);
        }
        args.extend(spec.extra_args.iter().cloned());
        NativeLaunchPlan {
            args,
            binds_session_id_as_native_id: false,
            uses_json_mcp_config: false,
            uses_codex_mcp_env: true,
        }
    }
}

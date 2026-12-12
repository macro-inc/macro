//! Parameterized pure zero-I/O [`HarnessAdapter`] for harnesses that do not
//! yet write a native JSONL transcript (relying on MCP push updates).
//!
//! Adding a native adapter for OpenCode, Antigravity, Gemini CLI, etc. later
//! only replaces its single static entry in [`super::adapter_for`] with zero
//! changes to callers.

use std::path::{Path, PathBuf};

use agent_fold_core::transcript::LogEvent;
use serde_json::Value;

use super::{
    DialogRecognition, EffortCommand, FooterSettings, HarnessAdapter, ModelEffortPreset,
    ModelOption, NativeLaunchPlan, NativeLaunchSpec, OpenTool, PickerStage, PolicyDenialNotice,
    SlashCommandSpec, ToolTrackAction, TranscriptFold, TranscriptSearchPlan,
};
use crate::domain::{
    HarnessKind, LogicalKey, ModelSlug, NativeSessionId, ReasoningEffort, ScreenSnapshot,
};

/// Parameterized push-only adapter shared across harnesses without a native
/// JSONL transcript fold or TUI scraper.
pub struct PushOnlyAdapter {
    kind: HarnessKind,
    display_name: &'static str,
}

impl PushOnlyAdapter {
    pub const fn new(kind: HarnessKind, display_name: &'static str) -> Self {
        Self { kind, display_name }
    }
}

pub static OPENCODE_ADAPTER: PushOnlyAdapter =
    PushOnlyAdapter::new(HarnessKind::OpenCode, "OpenCode");
pub static CURSOR_ADAPTER: PushOnlyAdapter = PushOnlyAdapter::new(HarnessKind::Cursor, "Cursor");
pub static WINDSURF_ADAPTER: PushOnlyAdapter =
    PushOnlyAdapter::new(HarnessKind::Windsurf, "Windsurf");
pub static ANTIGRAVITY_ADAPTER: PushOnlyAdapter =
    PushOnlyAdapter::new(HarnessKind::Antigravity, "Antigravity");
pub static GEMINI_CLI_ADAPTER: PushOnlyAdapter =
    PushOnlyAdapter::new(HarnessKind::GeminiCli, "Gemini CLI");
pub static GENERIC_ADAPTER: PushOnlyAdapter = PushOnlyAdapter::new(HarnessKind::Generic, "agent");

struct PushOnlyTranscriptFold;

impl TranscriptFold for PushOnlyTranscriptFold {
    fn feed_line(&mut self, _line: &str) -> Vec<LogEvent> {
        Vec::new()
    }

    fn supports_native_jsonl(&self) -> bool {
        false
    }
}

impl HarnessAdapter for PushOnlyAdapter {
    fn kind(&self) -> HarnessKind {
        self.kind
    }

    fn display_name(&self) -> &'static str {
        self.display_name
    }

    fn herdr_kind(&self) -> Option<&'static str> {
        None
    }

    fn reports_osc_status(&self) -> bool {
        false
    }

    fn exit_command(&self) -> &'static str {
        "/exit"
    }

    fn new_transcript_fold(&self) -> Box<dyn TranscriptFold> {
        Box::new(PushOnlyTranscriptFold)
    }

    fn transcript_search_plan(
        &self,
        _home: &Path,
        _cwd: &Path,
        _native_id: Option<&NativeSessionId>,
    ) -> TranscriptSearchPlan {
        TranscriptSearchPlan::None
    }

    fn parse_transcript_cwd(&self, _first_line: &str) -> Option<PathBuf> {
        None
    }

    fn classify_dialog(
        &self,
        _screen: &ScreenSnapshot,
        _open_tool: Option<&OpenTool>,
    ) -> DialogRecognition {
        DialogRecognition::Unrecognized
    }

    fn track_open_tool(&self, _update: &Value) -> ToolTrackAction {
        ToolTrackAction::None
    }

    fn rewrite_acp_error(&self, _message: &mut Value) -> Option<PolicyDenialNotice> {
        None
    }

    fn default_models(&self) -> &'static [(&'static str, &'static str)] {
        &[]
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
        Vec::new()
    }

    fn is_native_control_command(&self, _text: &str) -> bool {
        false
    }

    fn parse_effort_command(&self, _text: &str) -> Option<Result<EffortCommand, &'static str>> {
        None
    }

    fn model_switch_prompt(&self, _model: &ModelSlug) -> Option<String> {
        None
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
        _model: &ModelSlug,
        _before: &ScreenSnapshot,
        _after: &ScreenSnapshot,
    ) -> bool {
        false
    }

    fn resume_args(&self, _native_id: &NativeSessionId) -> Vec<String> {
        Vec::new()
    }

    fn build_launch_args(&self, spec: &NativeLaunchSpec<'_>) -> NativeLaunchPlan {
        NativeLaunchPlan {
            args: spec.extra_args.to_vec(),
            binds_session_id_as_native_id: false,
            uses_json_mcp_config: false,
            uses_codex_mcp_env: false,
        }
    }
}

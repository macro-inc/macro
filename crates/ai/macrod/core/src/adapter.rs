//! Unified pure zero-I/O behavioral contract for coding-agent harnesses.
//!
//! Every harness-specific quirk (TUI screen scraping, permission dialogs, exit
//! confirmations, model/effort pickers, slash commands, transcript discovery
//! planning, JSONL folding, and ACP policy-denial rewrites) lives inside one
//! cohesive [`HarnessAdapter`] implementation. Callers resolve
//! `&'static dyn HarnessAdapter` via [`adapter_for`] and never branch on
//! [`HarnessKind`].

pub mod claude_code;
pub mod codex;
pub mod push_only;

#[cfg(test)]
mod test;

use std::path::{Path, PathBuf};

use agent_fold_core::transcript::LogEvent;
use serde_json::Value;

use crate::domain::{
    HarnessKind, LogicalKey, ModelSlug, NativeSessionId, ReasoningEffort, ScreenSnapshot,
};

/// Result of inspecting a blocked native TUI screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogRecognition {
    /// A recognized permission prompt with a known safe affirmative shortcut.
    Permission(PermissionDialog),
    /// A recognized exit confirmation that can be safely dismissed (e.g. Claude "Stay").
    ExitConfirmation { dismiss_key: LogicalKey },
    /// Unrecognized or free-form interactive prompt; never press keys remotely.
    Unrecognized,
}

/// Recognized permission prompt on a native agent TUI screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionDialog {
    pub title: String,
    pub approve_key: LogicalKey,
    pub reject_key: LogicalKey,
    /// Native "don't ask again" shortcut printed in the dialog, if any.
    pub native_always: Option<NativeAlwaysChoice>,
    /// Fallback session-scoped standing approval key, if derivable.
    pub standing_scope: Option<StandingScope>,
}

/// A dialog's own "don't ask again" shortcut and wording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeAlwaysChoice {
    pub key: LogicalKey,
    pub label: String,
}

/// Session-scoped standing approval key and display label used when a native
/// dialog has no built-in "don't ask again" shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandingScope {
    /// Stable dedup key stored in the session's `always_allowed` set.
    pub key: String,
    /// Human-readable label shown in Macro's "Always allow <display> in this session".
    pub display: String,
}

/// The tool call a transcript reports as currently running, which a permission
/// dialog may correspond to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTool {
    pub id: String,
    pub title: String,
    /// The agent's own tool name, such as `Bash`.
    pub name: Option<String>,
}

/// State transition emitted by [`HarnessAdapter::track_open_tool`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolTrackAction {
    Opened(OpenTool),
    Closed { id: String },
    None,
}

/// Declarative plan describing where a thin FS adapter should look for a
/// harness's native JSONL transcript (zero I/O inside `macrod_core`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptSearchPlan {
    /// Check `preferred` first, then scan `<scan_root>/<subdir>/<filename>`.
    ExactThenScan {
        preferred: PathBuf,
        scan_root: PathBuf,
        filename: String,
    },
    /// Recursive scan under `root` matching `prefix`..`suffix`, optionally
    /// falling back to the newest unclaimed file whose first-line `cwd` matches.
    RecursiveSuffixOrNewest {
        root: PathBuf,
        prefix: &'static str,
        required_suffix: Option<String>,
        fallback_newest_in_cwd: bool,
    },
    /// Harness does not write a native JSONL transcript (uses MCP push updates).
    None,
}

/// Stage of an interactive native model/effort picker flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerStage {
    Model,
    Effort,
    AdvancedEffort,
    Confirmation,
}

/// Effort value parsed from a live status footer or `/effort` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EffortSetting {
    /// The model's configured default effort (`"default"`).
    Default,
    /// An explicit reasoning effort level.
    Level(ReasoningEffort),
}

impl EffortSetting {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Level(level) => level.as_str(),
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        if raw == "default" {
            return Some(Self::Default);
        }
        ReasoningEffort::parse(raw).ok().map(Self::Level)
    }
}

/// Parsed `/effort` command action for harnesses that translate `/effort`
/// through their native picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffortCommand {
    /// Show the current model/effort status without changing anything.
    Status,
    /// Change to either the model's default or a specific effort level.
    Change(EffortSetting),
}

/// Model and effort read from a native TUI's status footer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FooterSettings {
    pub model: ModelSlug,
    pub effort: Option<EffortSetting>,
}

/// Slash command advertised to Macro via `available_commands_update`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashCommandSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub input_hint: Option<&'static str>,
}

/// One model option exposed in ACP session config options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelOption {
    pub id: String,
    pub display_name: String,
}

/// Reasoning-effort preset metadata for a single model from a models cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelEffortPreset {
    pub supported_levels: Vec<ReasoningEffort>,
    pub default_level: Option<ReasoningEffort>,
}

/// Structured, operator-safe summary returned when an adapter rewrites a raw
/// ACP error carrying local host-policy paths into a [`FailureNotice`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyDenialNotice {
    pub requested_mode: &'static str,
    pub restriction_kind: &'static str,
    pub summary: String,
}

/// Pure inputs to build native CLI launch arguments for `herdr-acp`.
#[derive(Debug, Clone)]
pub struct NativeLaunchSpec<'a> {
    pub session_id: &'a str,
    pub model: &'a ModelSlug,
    pub resume_native_id: Option<&'a NativeSessionId>,
    pub permission_mode: Option<&'a str>,
    pub mcp_config_path: Option<&'a Path>,
    pub extra_args: &'a [String],
}

/// Pure launch argument plan returned by [`HarnessAdapter::build_launch_args`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeLaunchPlan {
    pub args: Vec<String>,
    /// Whether this harness accepts a caller-chosen `--session-id` (so its
    /// native session ID is known immediately at launch time).
    pub binds_session_id_as_native_id: bool,
    /// Whether this harness reads MCP servers from a JSON `--mcp-config` file
    /// rather than Codex-style environment config.
    pub uses_json_mcp_config: bool,
    /// Whether this harness uses Codex-style MCP config/env injection.
    pub uses_codex_mcp_env: bool,
}

/// Pure, stateful JSONL line folder behind a trait object.
pub trait TranscriptFold: Send + Sync {
    fn feed_line(&mut self, line: &str) -> Vec<LogEvent>;
    fn supports_native_jsonl(&self) -> bool;
}

/// Unified pure zero-I/O behavioral contract for a coding-agent harness.
///
/// Per `CS-33`, no method has a default implementation: every harness adapter
/// consciously declares each decision.
pub trait HarnessAdapter: Send + Sync {
    // --- Identity & capabilities ---
    fn kind(&self) -> HarnessKind;
    fn display_name(&self) -> &'static str;
    fn herdr_kind(&self) -> Option<&'static str>;
    fn reports_osc_status(&self) -> bool;
    fn exit_command(&self) -> &'static str;

    // --- Transcript folding & pure discovery planning ---
    fn new_transcript_fold(&self) -> Box<dyn TranscriptFold>;
    fn transcript_search_plan(
        &self,
        home: &Path,
        cwd: &Path,
        native_id: Option<&NativeSessionId>,
    ) -> TranscriptSearchPlan;
    fn parse_transcript_cwd(&self, first_line: &str) -> Option<PathBuf>;

    // --- Pure TUI dialog & permission recognition ---
    fn classify_dialog(
        &self,
        screen: &ScreenSnapshot,
        open_tool: Option<&OpenTool>,
    ) -> DialogRecognition;
    fn track_open_tool(&self, update: &Value) -> ToolTrackAction;

    // --- Pure ACP error/policy rewriting ---
    fn rewrite_acp_error(&self, message: &mut Value) -> Option<PolicyDenialNotice>;

    // --- Pure native CLI launch, commands, model & effort picker logic ---
    fn default_models(&self) -> &'static [(&'static str, &'static str)];
    fn parse_models_cache(&self, raw_json: &str) -> Option<Vec<ModelOption>>;
    fn parse_model_effort_preset(
        &self,
        raw_json: &str,
        model: &ModelSlug,
    ) -> Option<ModelEffortPreset>;
    fn models_cache_relative_path(&self) -> Option<&'static str>;
    fn supports_effort_config(&self) -> bool;
    fn available_commands(&self) -> Vec<SlashCommandSpec>;
    fn is_native_control_command(&self, text: &str) -> bool;
    fn parse_effort_command(&self, text: &str) -> Option<Result<EffortCommand, &'static str>>;
    fn model_switch_prompt(&self, model: &ModelSlug) -> Option<String>;
    fn parse_status_footer(&self, screen: &ScreenSnapshot) -> Option<FooterSettings>;
    fn next_picker_step(
        &self,
        stage: PickerStage,
        model: &ModelSlug,
        effort: Option<ReasoningEffort>,
        screen: &ScreenSnapshot,
    ) -> Option<(LogicalKey, PickerStage)>;
    fn confirm_model_change(
        &self,
        model: &ModelSlug,
        before: &ScreenSnapshot,
        after: &ScreenSnapshot,
    ) -> bool;
    fn resume_args(&self, native_id: &NativeSessionId) -> Vec<String>;
    fn build_launch_args(&self, spec: &NativeLaunchSpec<'_>) -> NativeLaunchPlan;
}

/// Every registered adapter, used by policy hooks that inspect frames from an
/// arbitrary primary ACP subprocess.
pub const ALL_ADAPTERS: &[&'static dyn HarnessAdapter] = &[
    &claude_code::CLAUDE_CODE_ADAPTER,
    &codex::CODEX_ADAPTER,
    &push_only::OPENCODE_ADAPTER,
    &push_only::CURSOR_ADAPTER,
    &push_only::WINDSURF_ADAPTER,
    &push_only::ANTIGRAVITY_ADAPTER,
    &push_only::GEMINI_CLI_ADAPTER,
    &push_only::GENERIC_ADAPTER,
];

/// Single dispatch point in the entire codebase mapping [`HarnessKind`] to its
/// cohesive static adapter.
#[must_use]
pub fn adapter_for(kind: HarnessKind) -> &'static dyn HarnessAdapter {
    match kind {
        HarnessKind::ClaudeCode => &claude_code::CLAUDE_CODE_ADAPTER,
        HarnessKind::Codex => &codex::CODEX_ADAPTER,
        HarnessKind::OpenCode => &push_only::OPENCODE_ADAPTER,
        HarnessKind::Cursor => &push_only::CURSOR_ADAPTER,
        HarnessKind::Windsurf => &push_only::WINDSURF_ADAPTER,
        HarnessKind::Antigravity => &push_only::ANTIGRAVITY_ADAPTER,
        HarnessKind::GeminiCli => &push_only::GEMINI_CLI_ADAPTER,
        HarnessKind::Generic => &push_only::GENERIC_ADAPTER,
    }
}

/// Shared helper to clip a command/reason title for ACP permission prompts.
pub(crate) fn clip_title(text: &str) -> String {
    const LIMIT: usize = 80;
    let mut clipped: String = text.chars().take(LIMIT).collect();
    if text.chars().count() > LIMIT {
        clipped.push('…');
    }
    clipped
}

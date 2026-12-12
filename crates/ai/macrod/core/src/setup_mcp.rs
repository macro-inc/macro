//! Pure, zero-I/O harness MCP configuration merger, `/macro-rc` command/skill
//! renderer, stable launcher path resolver, and install manifest model.
//!
//! All filesystem and process I/O lives in `macrod_cli::mcp_setup`. This
//! module enforces every safety invariant deterministically:
//! - Lossless JSON (`serde_json::Map`) and comment-preserving TOML (`toml_edit`)
//!   merging touching ONLY the `macrod` server entry.
//! - Corrupt-file and JSONC-with-comments refusal (never clobbers user configs;
//!   returns a clear warning plus an exact manual snippet).
//! - Managed marker enforcement (`<!-- managed-by: macrod; do not edit -->` /
//!   `# managed-by: macrod; do not edit`) so hand-edited `/macro-rc` files are
//!   never overwritten without `--force` and never deleted on `--uninstall`.
//! - Stable launcher path resolution so self-updates never leave harness configs
//!   pointing at pruned `versions/<tag>/macrod-core.exe` folders.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use toml_edit::{Array, DocumentMut, Item, Table};

use crate::model::HarnessKind;

#[cfg(test)]
mod test;

/// Managed-file header written at line 1 of every Markdown `/macro-rc` skill or
/// command file installed by `macrod setup-mcp`.
pub const MARKDOWN_MANAGED_MARKER: &str = "<!-- managed-by: macrod; do not edit -->";

/// Managed-file header written at line 1 of every TOML `/macro-rc` command file
/// (Gemini CLI) installed by `macrod setup-mcp`.
pub const TOML_MANAGED_MARKER: &str = "# managed-by: macrod; do not edit";

/// Current schema version of `~/.macrod/mcp-installs.json`.
pub const MANIFEST_VERSION: u32 = 1;

/// MCP server key written inside each harness's MCP servers object/table.
pub const MACROD_SERVER_KEY: &str = "macrod";

const MARKDOWN_MACRO_RC_BODY: &str = "\
---
name: macro-rc
description: Connect this live session to Macro remote control and return a clickable link
---
<!-- managed-by: macrod; do not edit -->
Call the `macro_remote_connect` tool from the `macrod` MCP server to hook this session up to Macro.
- Pass a concise `title` summarizing what we are currently working on (and optional `$ARGUMENTS` if provided).
- If the tool says this harness has no native transcript, also include a brief `summary` of our conversation so far.
- Reply immediately with the clickable Macro session URL returned by the tool and a one-line note on whether remote steering is live or observe-only.
";

const TOML_MACRO_RC_BODY: &str = "\
# managed-by: macrod; do not edit
description = \"Connect this live session to Macro remote control and return a clickable link\"
prompt = \"\"\"
Call the `macro_remote_connect` tool from the `macrod` MCP server to hook this session up to Macro.
- Pass a concise `title` summarizing what we are currently working on (and optional `{{args}}` if provided).
- If the tool says this harness has no native transcript, also include a brief `summary` of our conversation so far.
- Reply immediately with the clickable Macro session URL returned by the tool and a one-line note on whether remote steering is live or observe-only.
\"\"\"
";

/// The 7 coding-agent harnesses supported by `macrod setup-mcp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpHarness {
    ClaudeCode,
    Codex,
    Cursor,
    Windsurf,
    OpenCode,
    Antigravity,
    GeminiCli,
}

impl McpHarness {
    /// All 7 supported harnesses in canonical display order.
    pub const ALL: &'static [Self] = &[
        Self::ClaudeCode,
        Self::Codex,
        Self::Cursor,
        Self::Windsurf,
        Self::OpenCode,
        Self::Antigravity,
        Self::GeminiCli,
    ];

    /// Short CLI slug used by `--only <slug,...>`.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
            Self::Cursor => "cursor",
            Self::Windsurf => "windsurf",
            Self::OpenCode => "opencode",
            Self::Antigravity => "antigravity",
            Self::GeminiCli => "gemini",
        }
    }

    /// Human-readable harness name shown in CLI output and the TUI.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
            Self::Cursor => "Cursor",
            Self::Windsurf => "Windsurf",
            Self::OpenCode => "OpenCode",
            Self::Antigravity => "Antigravity",
            Self::GeminiCli => "Gemini CLI",
        }
    }

    /// Config file format for this harness.
    #[must_use]
    pub const fn config_format(self) -> ConfigFormat {
        match self {
            Self::Codex => ConfigFormat::Toml,
            Self::ClaudeCode
            | Self::Cursor
            | Self::Windsurf
            | Self::OpenCode
            | Self::Antigravity
            | Self::GeminiCli => ConfigFormat::Json,
        }
    }

    /// Key path recorded in `~/.macrod/mcp-installs.json`.
    #[must_use]
    pub const fn config_key_path(self) -> &'static str {
        match self {
            Self::Codex => "mcp_servers.macrod",
            Self::OpenCode => "mcp.macrod",
            Self::ClaudeCode
            | Self::Cursor
            | Self::Windsurf
            | Self::Antigravity
            | Self::GeminiCli => "mcpServers.macrod",
        }
    }

    /// Top-level JSON parent object key (for JSON-backed harnesses).
    #[must_use]
    pub const fn json_parent_key(self) -> &'static str {
        match self {
            Self::OpenCode => "mcp",
            Self::ClaudeCode
            | Self::Codex
            | Self::Cursor
            | Self::Windsurf
            | Self::Antigravity
            | Self::GeminiCli => "mcpServers",
        }
    }

    /// MCP config file path relative to the user's home directory.
    ///
    /// For OpenCode, honors `.config/opencode/opencode.jsonc` when that file
    /// already exists so we never create a conflicting `opencode.json` beside it.
    #[must_use]
    pub fn config_relative_path(self, opencode_jsonc_exists: bool) -> PathBuf {
        match self {
            Self::ClaudeCode => PathBuf::from(".claude.json"),
            Self::Codex => PathBuf::from(".codex").join("config.toml"),
            Self::Cursor => PathBuf::from(".cursor").join("mcp.json"),
            Self::Windsurf => PathBuf::from(".codeium")
                .join("windsurf")
                .join("mcp_config.json"),
            Self::OpenCode => {
                let filename = if opencode_jsonc_exists {
                    "opencode.jsonc"
                } else {
                    "opencode.json"
                };
                PathBuf::from(".config").join("opencode").join(filename)
            }
            Self::Antigravity => PathBuf::from(".gemini")
                .join("config")
                .join("mcp_config.json"),
            Self::GeminiCli => PathBuf::from(".gemini").join("settings.json"),
        }
    }

    /// `/macro-rc` command/skill files to install relative to the user's home directory.
    #[must_use]
    pub fn command_files(self) -> Vec<CommandFileSpec> {
        match self {
            Self::ClaudeCode => vec![CommandFileSpec {
                relative_path: PathBuf::from(".claude")
                    .join("skills")
                    .join("macro-rc")
                    .join("SKILL.md"),
                format: CommandFormat::Markdown,
            }],
            Self::Codex => vec![
                CommandFileSpec {
                    relative_path: PathBuf::from(".codex").join("prompts").join("macro-rc.md"),
                    format: CommandFormat::Markdown,
                },
                CommandFileSpec {
                    relative_path: PathBuf::from(".codex")
                        .join("skills")
                        .join("macro-rc")
                        .join("SKILL.md"),
                    format: CommandFormat::Markdown,
                },
            ],
            Self::Cursor => vec![CommandFileSpec {
                relative_path: PathBuf::from(".cursor")
                    .join("commands")
                    .join("macro-rc.md"),
                format: CommandFormat::Markdown,
            }],
            Self::Windsurf => vec![CommandFileSpec {
                relative_path: PathBuf::from(".codeium")
                    .join("windsurf")
                    .join("global_workflows")
                    .join("macro-rc.md"),
                format: CommandFormat::Markdown,
            }],
            Self::OpenCode => vec![CommandFileSpec {
                relative_path: PathBuf::from(".config")
                    .join("opencode")
                    .join("commands")
                    .join("macro-rc.md"),
                format: CommandFormat::Markdown,
            }],
            Self::Antigravity => vec![CommandFileSpec {
                relative_path: PathBuf::from(".gemini")
                    .join("config")
                    .join("skills")
                    .join("macro-rc")
                    .join("SKILL.md"),
                format: CommandFormat::Markdown,
            }],
            Self::GeminiCli => vec![CommandFileSpec {
                relative_path: PathBuf::from(".gemini")
                    .join("commands")
                    .join("macro-rc.toml"),
                format: CommandFormat::Toml,
            }],
        }
    }
}

impl From<McpHarness> for HarnessKind {
    fn from(harness: McpHarness) -> Self {
        match harness {
            McpHarness::ClaudeCode => Self::ClaudeCode,
            McpHarness::Codex => Self::Codex,
            McpHarness::Cursor => Self::Cursor,
            McpHarness::Windsurf => Self::Windsurf,
            McpHarness::OpenCode => Self::OpenCode,
            McpHarness::Antigravity => Self::Antigravity,
            McpHarness::GeminiCli => Self::GeminiCli,
        }
    }
}

impl fmt::Display for McpHarness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Invalid harness name passed to `--only`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "unknown harness `{0}`; expected one of: claude, codex, cursor, windsurf, opencode, antigravity, gemini"
)]
pub struct UnknownHarnessError(pub String);

impl FromStr for McpHarness {
    type Err = UnknownHarnessError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "claude" | "claude-code" | "claude_code" => Ok(Self::ClaudeCode),
            "codex" => Ok(Self::Codex),
            "cursor" => Ok(Self::Cursor),
            "windsurf" => Ok(Self::Windsurf),
            "opencode" | "open-code" | "open_code" => Ok(Self::OpenCode),
            "antigravity" | "agy" => Ok(Self::Antigravity),
            "gemini" | "gemini-cli" | "gemini_cli" => Ok(Self::GeminiCli),
            _ => Err(UnknownHarnessError(raw.to_owned())),
        }
    }
}

/// Serialization format of a harness's MCP configuration file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigFormat {
    Json,
    Toml,
}

/// Format of a `/macro-rc` command or skill file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandFormat {
    Markdown,
    Toml,
}

/// Relative path and format of one `/macro-rc` command/skill file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandFileSpec {
    pub relative_path: PathBuf,
    pub format: CommandFormat,
}

/// Pure filesystem/PATH facts collected by the CLI for harness detection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DetectionFacts {
    pub claude_on_path: bool,
    pub claude_dir_exists: bool,
    pub codex_on_path: bool,
    pub codex_dir_exists: bool,
    pub cursor_on_path: bool,
    pub cursor_dir_exists: bool,
    pub windsurf_dir_exists: bool,
    pub opencode_on_path: bool,
    pub opencode_dir_exists: bool,
    pub agy_on_path: bool,
    pub antigravity_dir_exists: bool,
    pub gemini_on_path: bool,
    pub gemini_settings_exists: bool,
}

/// Whether `harness` is detected as installed on this machine.
#[must_use]
pub const fn is_harness_detected(harness: McpHarness, facts: &DetectionFacts) -> bool {
    match harness {
        McpHarness::ClaudeCode => facts.claude_on_path || facts.claude_dir_exists,
        McpHarness::Codex => facts.codex_on_path || facts.codex_dir_exists,
        McpHarness::Cursor => facts.cursor_dir_exists || facts.cursor_on_path,
        McpHarness::Windsurf => facts.windsurf_dir_exists,
        McpHarness::OpenCode => facts.opencode_on_path || facts.opencode_dir_exists,
        McpHarness::Antigravity => facts.antigravity_dir_exists || facts.agy_on_path,
        McpHarness::GeminiCli => facts.gemini_on_path || facts.gemini_settings_exists,
    }
}

/// Render the canonical managed `/macro-rc` file contents for `format`.
#[must_use]
pub const fn render_macro_rc(format: CommandFormat) -> &'static str {
    match format {
        CommandFormat::Markdown => MARKDOWN_MACRO_RC_BODY,
        CommandFormat::Toml => TOML_MACRO_RC_BODY,
    }
}

/// Whether `contents` carries a `macrod` managed-file marker.
///
/// For Markdown, accepts the marker either immediately after a leading
/// `--- ... ---` YAML frontmatter block (the canonical format so skill and
/// command frontmatter parsers see `---` at line 1 byte 0) OR on line 1
/// (backwards-compatible with previously generated managed files).
#[must_use]
pub fn has_managed_marker(contents: &str, format: CommandFormat) -> bool {
    let stripped = contents.strip_prefix('\u{feff}').unwrap_or(contents);
    let mut lines = stripped.lines();
    let first_line = lines.next().unwrap_or("").trim();
    match format {
        CommandFormat::Markdown => {
            if is_markdown_marker(first_line) {
                return true;
            }
            if first_line == "---" {
                for line in lines.by_ref() {
                    if line.trim() == "---" {
                        let next_non_empty = lines.map(str::trim).find(|line| !line.is_empty());
                        return next_non_empty.is_some_and(is_markdown_marker);
                    }
                }
            }
            false
        }
        CommandFormat::Toml => first_line.starts_with("# managed-by: macrod"),
    }
}

fn is_markdown_marker(line: &str) -> bool {
    line.starts_with("<!-- managed-by: macrod") && line.ends_with("-->")
}

/// Decision for installing/updating a `/macro-rc` command or skill file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandWritePlan {
    /// Write the rendered managed file (new file, updated managed file, or `--force`).
    Write(&'static str),
    /// Existing file already matches byte-for-byte.
    Unchanged,
    /// Existing file lacks our managed marker and `--force` was not passed.
    RefusedHandEdited,
}

/// Decide whether a `/macro-rc` command/skill file may be written.
#[must_use]
pub fn plan_command_file_write(
    existing: Option<&str>,
    format: CommandFormat,
    force: bool,
) -> CommandWritePlan {
    let desired = render_macro_rc(format);
    match existing {
        None => CommandWritePlan::Write(desired),
        Some(current) if current == desired => CommandWritePlan::Unchanged,
        Some(current) if force || has_managed_marker(current, format) => {
            CommandWritePlan::Write(desired)
        }
        Some(_) => CommandWritePlan::RefusedHandEdited,
    }
}

/// Decision for uninstalling a `/macro-rc` command or skill file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandRemovePlan {
    /// File is absent; nothing to remove.
    NotPresent,
    /// File carries our managed marker and should be deleted.
    Remove,
    /// File lacks our managed marker; leave the user's file untouched.
    SkipHandEdited,
}

/// Decide whether a `/macro-rc` command/skill file may be deleted on uninstall.
#[must_use]
pub fn plan_command_file_remove(
    existing: Option<&str>,
    format: CommandFormat,
) -> CommandRemovePlan {
    match existing {
        None => CommandRemovePlan::NotPresent,
        Some(current) if has_managed_marker(current, format) => CommandRemovePlan::Remove,
        Some(_) => CommandRemovePlan::SkipHandEdited,
    }
}

/// Result of merging the `macrod` MCP server entry into a harness config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeOutcome {
    /// Updated file contents ready to write atomically.
    Updated(String),
    /// The file already contains the exact `macrod` MCP entry.
    Unchanged,
}

/// Result of removing the `macrod` MCP server entry from a harness config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoveOutcome {
    /// Updated file contents with ONLY `macrod` removed.
    Removed(String),
    /// `macrod` was not configured in this file.
    NotPresent,
}

/// Read-only status of a harness's MCP config file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpConfigState {
    /// `macrod` MCP entry is present with the configured command.
    Configured { command: String },
    /// Config file does not exist or has no `macrod` entry.
    NotConfigured,
    /// Config file exists but could not be parsed strictly (e.g. corrupt or JSONC comments).
    Unparseable { reason: String },
}

/// Why merging or removing a harness config was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigMergeError {
    #[error("config could not be parsed strictly ({reason}); refusing to overwrite")]
    ParseFailed { reason: String, snippet: String },
    #[error("config has unexpected structure ({reason}); refusing to overwrite")]
    UnexpectedShape { reason: String, snippet: String },
}

impl ConfigMergeError {
    /// The exact manual config snippet the user can copy into their file.
    #[must_use]
    pub fn snippet(&self) -> &str {
        match self {
            Self::ParseFailed { snippet, .. } | Self::UnexpectedShape { snippet, .. } => snippet,
        }
    }
}

/// Exact manual configuration snippet shown when a file cannot be edited safely.
#[must_use]
pub fn manual_snippet(harness: McpHarness, macrod_bin: &str) -> String {
    match harness.config_format() {
        ConfigFormat::Toml => {
            let mut doc = DocumentMut::new();
            let mut parent = Table::new();
            parent.set_implicit(true);
            let mut entry = Table::new();
            entry["command"] = toml_edit::value(macrod_bin);
            let mut args = Array::new();
            args.push("mcp");
            entry["args"] = toml_edit::value(args);
            parent[MACROD_SERVER_KEY] = Item::Table(entry);
            doc["mcp_servers"] = Item::Table(parent);
            doc.to_string().trim_end().to_owned()
        }
        ConfigFormat::Json => {
            let mut servers = Map::new();
            servers.insert(
                MACROD_SERVER_KEY.to_owned(),
                desired_json_entry(harness, macrod_bin),
            );
            let mut root = Map::new();
            root.insert(harness.json_parent_key().to_owned(), Value::Object(servers));
            serde_json::to_string_pretty(&Value::Object(root))
                .expect("MCP JSON snippet is always serializable")
        }
    }
}

fn desired_json_entry(harness: McpHarness, macrod_bin: &str) -> Value {
    match harness {
        McpHarness::ClaudeCode => serde_json::json!({
            "type": "stdio",
            "command": macrod_bin,
            "args": ["mcp"],
        }),
        McpHarness::OpenCode => serde_json::json!({
            "type": "local",
            "command": [macrod_bin, "mcp"],
            "enabled": true,
        }),
        McpHarness::Cursor
        | McpHarness::Windsurf
        | McpHarness::Antigravity
        | McpHarness::GeminiCli
        | McpHarness::Codex => serde_json::json!({
            "command": macrod_bin,
            "args": ["mcp"],
        }),
    }
}

/// Merge the `macrod` MCP server entry into `existing` for `harness`.
///
/// Never clobbers sibling keys, never overwrites corrupt or JSONC-commented files,
/// and returns [`MergeOutcome::Unchanged`] when the entry already matches.
pub fn merge_mcp_config(
    harness: McpHarness,
    existing: Option<&str>,
    macrod_bin: &str,
) -> Result<MergeOutcome, ConfigMergeError> {
    match harness.config_format() {
        ConfigFormat::Json => merge_json_mcp_config(harness, existing, macrod_bin),
        ConfigFormat::Toml => merge_codex_toml_config(existing, macrod_bin),
    }
}

/// Remove ONLY the `macrod` MCP server entry from `existing` for `harness`.
///
/// Preserves all sibling keys and comments, and refuses to rewrite unparseable files.
pub fn remove_mcp_config(
    harness: McpHarness,
    existing: &str,
) -> Result<RemoveOutcome, ConfigMergeError> {
    match harness.config_format() {
        ConfigFormat::Json => remove_json_mcp_config(harness, existing),
        ConfigFormat::Toml => remove_codex_toml_config(existing),
    }
}

/// Inspect `existing` (read-only) to determine whether `macrod` is configured.
#[must_use]
pub fn inspect_mcp_config(harness: McpHarness, existing: Option<&str>) -> McpConfigState {
    let Some(raw) = existing else {
        return McpConfigState::NotConfigured;
    };
    if raw.trim().is_empty() {
        return McpConfigState::NotConfigured;
    }
    match harness.config_format() {
        ConfigFormat::Json => inspect_json_mcp_config(harness, raw),
        ConfigFormat::Toml => inspect_codex_toml_config(raw),
    }
}

fn merge_json_mcp_config(
    harness: McpHarness,
    existing: Option<&str>,
    macrod_bin: &str,
) -> Result<MergeOutcome, ConfigMergeError> {
    let snippet = || manual_snippet(harness, macrod_bin);
    let mut root = match existing {
        None => Map::new(),
        Some(raw) if raw.trim().is_empty() => Map::new(),
        Some(raw) => {
            let parsed: Value =
                serde_json::from_str(raw).map_err(|err| ConfigMergeError::ParseFailed {
                    reason: err.to_string(),
                    snippet: snippet(),
                })?;
            match parsed {
                Value::Object(map) => map,
                _ => {
                    return Err(ConfigMergeError::UnexpectedShape {
                        reason: "top-level JSON value must be an object".to_owned(),
                        snippet: snippet(),
                    });
                }
            }
        }
    };

    let parent_key = harness.json_parent_key();
    let desired = desired_json_entry(harness, macrod_bin);

    let servers = match root.get_mut(parent_key) {
        Some(Value::Object(map)) => map,
        Some(_) => {
            return Err(ConfigMergeError::UnexpectedShape {
                reason: format!("`{parent_key}` must be a JSON object"),
                snippet: snippet(),
            });
        }
        None => {
            root.insert(parent_key.to_owned(), Value::Object(Map::new()));
            root.get_mut(parent_key)
                .and_then(Value::as_object_mut)
                .expect("just inserted JSON object")
        }
    };

    if servers.get(MACROD_SERVER_KEY) == Some(&desired) {
        return Ok(MergeOutcome::Unchanged);
    }

    servers.insert(MACROD_SERVER_KEY.to_owned(), desired);
    let mut rendered = serde_json::to_string_pretty(&Value::Object(root))
        .expect("merged JSON object is always serializable");
    rendered.push('\n');
    Ok(MergeOutcome::Updated(rendered))
}

fn remove_json_mcp_config(
    harness: McpHarness,
    existing: &str,
) -> Result<RemoveOutcome, ConfigMergeError> {
    if existing.trim().is_empty() {
        return Ok(RemoveOutcome::NotPresent);
    }
    let snippet = || manual_snippet(harness, "macrod");
    let parsed: Value =
        serde_json::from_str(existing).map_err(|err| ConfigMergeError::ParseFailed {
            reason: err.to_string(),
            snippet: snippet(),
        })?;
    let mut root = match parsed {
        Value::Object(map) => map,
        _ => {
            return Err(ConfigMergeError::UnexpectedShape {
                reason: "top-level JSON value must be an object".to_owned(),
                snippet: snippet(),
            });
        }
    };

    let parent_key = harness.json_parent_key();
    let Some(servers_val) = root.get_mut(parent_key) else {
        return Ok(RemoveOutcome::NotPresent);
    };
    let Some(servers) = servers_val.as_object_mut() else {
        return Err(ConfigMergeError::UnexpectedShape {
            reason: format!("`{parent_key}` must be a JSON object"),
            snippet: snippet(),
        });
    };

    if servers.remove(MACROD_SERVER_KEY).is_none() {
        return Ok(RemoveOutcome::NotPresent);
    }

    let mut rendered = serde_json::to_string_pretty(&Value::Object(root))
        .expect("updated JSON object is always serializable");
    rendered.push('\n');
    Ok(RemoveOutcome::Removed(rendered))
}

fn inspect_json_mcp_config(harness: McpHarness, raw: &str) -> McpConfigState {
    let parsed: Value = match serde_json::from_str(raw) {
        Ok(value) => value,
        Err(err) => {
            return McpConfigState::Unparseable {
                reason: err.to_string(),
            };
        }
    };
    let Some(root) = parsed.as_object() else {
        return McpConfigState::Unparseable {
            reason: "top-level JSON value must be an object".to_owned(),
        };
    };
    let parent_key = harness.json_parent_key();
    let Some(parent) = root.get(parent_key) else {
        return McpConfigState::NotConfigured;
    };
    let Some(servers) = parent.as_object() else {
        return McpConfigState::Unparseable {
            reason: format!("`{parent_key}` must be a JSON object"),
        };
    };
    let Some(entry) = servers.get(MACROD_SERVER_KEY) else {
        return McpConfigState::NotConfigured;
    };
    let command = match harness {
        McpHarness::OpenCode => entry
            .get("command")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .and_then(Value::as_str),
        _ => entry.get("command").and_then(Value::as_str),
    };
    match command {
        Some(cmd) => McpConfigState::Configured {
            command: cmd.to_owned(),
        },
        None => McpConfigState::NotConfigured,
    }
}

fn merge_codex_toml_config(
    existing: Option<&str>,
    macrod_bin: &str,
) -> Result<MergeOutcome, ConfigMergeError> {
    let snippet = || manual_snippet(McpHarness::Codex, macrod_bin);
    let raw = existing.unwrap_or("");
    let mut doc = raw
        .parse::<DocumentMut>()
        .map_err(|err| ConfigMergeError::ParseFailed {
            reason: err.to_string(),
            snippet: snippet(),
        })?;

    if let Some(existing_parent) = doc.get("mcp_servers") {
        if !existing_parent.is_table_like() {
            return Err(ConfigMergeError::UnexpectedShape {
                reason: "`mcp_servers` must be a TOML table".to_owned(),
                snippet: snippet(),
            });
        }
        if let Some(existing_entry) = existing_parent.get(MACROD_SERVER_KEY) {
            if !existing_entry.is_table_like() {
                return Err(ConfigMergeError::UnexpectedShape {
                    reason: "`mcp_servers.macrod` must be a TOML table".to_owned(),
                    snippet: snippet(),
                });
            }
            let same_cmd = existing_entry
                .get("command")
                .and_then(Item::as_str)
                .is_some_and(|cmd| cmd == macrod_bin);
            let same_args = existing_entry
                .get("args")
                .and_then(Item::as_array)
                .is_some_and(|arr| {
                    arr.len() == 1 && arr.get(0).and_then(toml_edit::Value::as_str) == Some("mcp")
                });
            if same_cmd && same_args {
                return Ok(MergeOutcome::Unchanged);
            }
        }
    }

    if doc.get("mcp_servers").is_none() {
        let mut parent = Table::new();
        parent.set_implicit(true);
        doc["mcp_servers"] = Item::Table(parent);
    }

    let parent = doc
        .get_mut("mcp_servers")
        .and_then(Item::as_table_like_mut)
        .expect("mcp_servers was validated as table-like");

    if parent.get(MACROD_SERVER_KEY).is_none() {
        parent.insert(MACROD_SERVER_KEY, Item::Table(Table::new()));
    }

    let entry = parent
        .get_mut(MACROD_SERVER_KEY)
        .and_then(Item::as_table_like_mut)
        .expect("mcp_servers.macrod was validated as table-like");
    entry.insert("command", toml_edit::value(macrod_bin));
    let mut args = Array::new();
    args.push("mcp");
    entry.insert("args", toml_edit::value(args));

    let mut rendered = doc.to_string();
    if !rendered.is_empty() && !rendered.ends_with('\n') {
        rendered.push('\n');
    }
    Ok(MergeOutcome::Updated(rendered))
}

fn remove_codex_toml_config(existing: &str) -> Result<RemoveOutcome, ConfigMergeError> {
    if existing.trim().is_empty() {
        return Ok(RemoveOutcome::NotPresent);
    }
    let snippet = || manual_snippet(McpHarness::Codex, "macrod");
    let mut doc = existing
        .parse::<DocumentMut>()
        .map_err(|err| ConfigMergeError::ParseFailed {
            reason: err.to_string(),
            snippet: snippet(),
        })?;

    let Some(parent_item) = doc.get_mut("mcp_servers") else {
        return Ok(RemoveOutcome::NotPresent);
    };
    let Some(parent) = parent_item.as_table_like_mut() else {
        return Err(ConfigMergeError::UnexpectedShape {
            reason: "`mcp_servers` must be a TOML table".to_owned(),
            snippet: snippet(),
        });
    };

    if parent.remove(MACROD_SERVER_KEY).is_none() {
        return Ok(RemoveOutcome::NotPresent);
    }

    // Drop the now-empty implicit `[mcp_servers]` container so uninstalling the
    // only entry leaves no dangling table header behind.
    let drop_empty_parent = doc
        .get("mcp_servers")
        .and_then(Item::as_table)
        .is_some_and(|table| table.is_empty() && table.is_implicit());
    if drop_empty_parent {
        doc.remove("mcp_servers");
    }

    Ok(RemoveOutcome::Removed(doc.to_string()))
}

fn inspect_codex_toml_config(raw: &str) -> McpConfigState {
    let doc = match raw.parse::<DocumentMut>() {
        Ok(doc) => doc,
        Err(err) => {
            return McpConfigState::Unparseable {
                reason: err.to_string(),
            };
        }
    };
    let Some(parent) = doc.get("mcp_servers") else {
        return McpConfigState::NotConfigured;
    };
    if !parent.is_table_like() {
        return McpConfigState::Unparseable {
            reason: "`mcp_servers` must be a TOML table".to_owned(),
        };
    }
    let Some(entry) = parent.get(MACROD_SERVER_KEY) else {
        return McpConfigState::NotConfigured;
    };
    match entry.get("command").and_then(Item::as_str) {
        Some(cmd) => McpConfigState::Configured {
            command: cmd.to_owned(),
        },
        None => McpConfigState::NotConfigured,
    }
}

/// State manifest stored at `~/.macrod/mcp-installs.json` recording every file
/// and config key modified by `macrod setup-mcp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpInstallManifest {
    pub version: u32,
    pub macrod_bin: String,
    pub harnesses: BTreeMap<McpHarness, HarnessInstallRecord>,
}

impl McpInstallManifest {
    /// Empty manifest at the current schema version.
    #[must_use]
    pub fn new(macrod_bin: impl Into<String>) -> Self {
        Self {
            version: MANIFEST_VERSION,
            macrod_bin: macrod_bin.into(),
            harnesses: BTreeMap::new(),
        }
    }
}

/// Recorded MCP config and `/macro-rc` command files for one harness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessInstallRecord {
    pub config_path: PathBuf,
    pub config_key: String,
    pub command_files: Vec<PathBuf>,
}

/// Pure inputs for [`resolve_stable_launcher_path`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherPathInput {
    pub is_windows: bool,
    pub current_exe: Option<PathBuf>,
    pub unix_stable_candidate: Option<PathBuf>,
    pub unix_stable_exists: bool,
    pub windows_stable_candidate: Option<PathBuf>,
    pub windows_stable_exists: bool,
}

/// Resolve the stable `macrod` binary path written into harness MCP configs and
/// OS background service units.
///
/// - On Unix: prefers `~/.local/bin/macrod` when present, otherwise falls back
///   to `current_exe`, then `"macrod"`.
/// - On Windows: NEVER returns a versioned `versions/<tag>/macrod-core.exe`
///   path; rewrites that layout to `<root>/macrod.exe`, otherwise prefers
///   `%LOCALAPPDATA%\Programs\macrod\macrod.exe` when present, otherwise
///   `current_exe`, then `"macrod.exe"`.
#[must_use]
pub fn resolve_stable_launcher_path(input: &LauncherPathInput) -> PathBuf {
    if input.is_windows {
        if let Some(exe) = &input.current_exe
            && let Some(launcher) = windows_launcher_from_versioned_core(exe)
        {
            return launcher;
        }
        if input.windows_stable_exists
            && let Some(stable) = &input.windows_stable_candidate
        {
            return stable.clone();
        }
        return input
            .current_exe
            .clone()
            .unwrap_or_else(|| PathBuf::from("macrod.exe"));
    }

    if input.unix_stable_exists
        && let Some(stable) = &input.unix_stable_candidate
    {
        return stable.clone();
    }
    input
        .current_exe
        .clone()
        .unwrap_or_else(|| PathBuf::from("macrod"))
}

/// If `exe` is `<root>/versions/<tag>/macrod-core.exe` (with `/`, `\`, or mixed
/// Windows separators), return `<root>/macrod.exe` so configs never pin to an
/// ephemeral version folder.
#[must_use]
pub fn windows_launcher_from_versioned_core(exe: &Path) -> Option<PathBuf> {
    let raw = exe.to_string_lossy();
    let sep = if raw.contains('\\') { '\\' } else { '/' };
    let parts: Vec<&str> = raw
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() < 4 {
        return None;
    }
    let is_core = parts[parts.len() - 1].eq_ignore_ascii_case("macrod-core.exe");
    let is_versions = parts[parts.len() - 3].eq_ignore_ascii_case("versions");
    if !is_core || !is_versions {
        return None;
    }
    let prefix = parts[..parts.len() - 3].join(&sep.to_string());
    let leading = if raw.starts_with("\\\\") {
        "\\\\"
    } else if raw.starts_with('/') {
        "/"
    } else if raw.starts_with('\\') {
        "\\"
    } else {
        ""
    };
    Some(PathBuf::from(format!("{leading}{prefix}{sep}macrod.exe")))
}

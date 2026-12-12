//! Safe, idempotent local MCP harness configuration (`macrod setup-mcp`) and
//! `/macro-rc` command/skill installer across 7 coding harnesses.
//!
//! All pure merge, marker, detection, and stable-launcher logic lives in
//! [`macrod_core::setup_mcp`]. This module handles filesystem probing, atomic
//! permission-preserving writes (refusing symlinks on target config files),
//! `~/.macrod/mcp-installs.json` manifest persistence, CLI rendering, and
//! pairing-completion auto-configuration.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use macrod_core::setup_mcp::{
    CommandRemovePlan, CommandWritePlan, DetectionFacts, HarnessInstallRecord, LauncherPathInput,
    McpConfigState, McpHarness, McpInstallManifest, MergeOutcome, RemoveOutcome,
    inspect_mcp_config, is_harness_detected, merge_mcp_config, plan_command_file_remove,
    plan_command_file_write, remove_mcp_config, resolve_stable_launcher_path,
};
use rootcause::prelude::ResultExt as _;

use crate::computer;
use crate::config::Config;
use crate::executable;
use crate::mcp_server::ipc::user_home_dir;
use crate::profiles::MacrodHome;

pub(crate) mod fs;
#[cfg(test)]
mod test;

use fs::{
    ensure_no_symlink_components_under, read_regular_file_if_exists_under,
    remove_regular_file_under, write_preserving_permissions_under,
};

/// Manifest file inside `~/.macrod` tracking installed harness configs and `/macro-rc` files.
pub(crate) const MANIFEST_FILENAME: &str = "mcp-installs.json";

mod environment {
    macro_env_var::maybe_env_var! {
        pub struct MacrodNoAutoConfigureMcp;
    }
    macro_env_var::maybe_env_var! {
        pub struct Localappdata;
    }
}

/// CLI options for `macrod setup-mcp`.
#[derive(Debug, Clone, Default)]
pub(crate) struct SetupMcpOptions {
    /// Inspect configured harnesses without modifying any files.
    pub status: bool,
    /// Remove only `macrod` MCP entries and managed `/macro-rc` files.
    pub uninstall: bool,
    /// Restrict operation to specific harnesses (`--only claude,codex`).
    pub only: Option<Vec<McpHarness>>,
    /// Suppress routine stdout output (warnings still log or emit cleanly).
    pub quiet: bool,
    /// Overwrite hand-edited `/macro-rc` files lacking our managed marker.
    pub force: bool,
}

/// Environment dependencies injected for deterministic unit testing.
#[derive(Debug, Clone)]
pub(crate) struct SetupContext {
    pub home_dir: PathBuf,
    pub macrod_dir: PathBuf,
    pub search_paths: Vec<PathBuf>,
    pub current_exe: Option<PathBuf>,
    pub windows_local_app_data: Option<PathBuf>,
    pub is_windows: bool,
    pub is_macro_computer: bool,
}

impl SetupContext {
    /// Construct a context from the current user's machine environment.
    pub(crate) fn system() -> rootcause::Result<Self> {
        let home_dir = user_home_dir().ok_or_else(|| {
            rootcause::report!("no home directory: set HOME (USERPROFILE on Windows)")
        })?;
        let macrod_dir = MacrodHome::locate()?.directory().to_owned();
        let windows_local_app_data = environment::Localappdata::new()
            .and_then(|var| var.value().map(str::to_owned))
            .filter(|val| !val.is_empty())
            .map(PathBuf::from);
        Ok(Self {
            home_dir,
            macrod_dir,
            search_paths: executable::search_paths(),
            current_exe: std::env::current_exe().ok(),
            windows_local_app_data,
            is_windows: cfg!(windows),
            is_macro_computer: computer::is_macro_computer(),
        })
    }

    /// Resolve the stable `macrod` launcher binary path for configs and service units.
    pub(crate) fn stable_launcher_path(&self) -> PathBuf {
        let unix_stable_candidate = self.home_dir.join(".local").join("bin").join("macrod");
        let unix_stable_exists = unix_stable_candidate.is_file();

        let windows_stable_candidate = self
            .windows_local_app_data
            .as_ref()
            .map(|dir| dir.join("Programs").join("macrod").join("macrod.exe"));
        let windows_stable_exists = windows_stable_candidate
            .as_ref()
            .is_some_and(|path| path.is_file());

        resolve_stable_launcher_path(&LauncherPathInput {
            is_windows: self.is_windows,
            current_exe: self.current_exe.clone(),
            unix_stable_candidate: Some(unix_stable_candidate),
            unix_stable_exists,
            windows_stable_candidate,
            windows_stable_exists,
        })
    }

    fn manifest_path(&self) -> PathBuf {
        self.macrod_dir.join(MANIFEST_FILENAME)
    }

    fn opencode_jsonc_exists(&self) -> bool {
        let target = self
            .home_dir
            .join(".config")
            .join("opencode")
            .join("opencode.jsonc");
        ensure_no_symlink_components_under(&self.home_dir, &target).is_ok()
            && std::fs::symlink_metadata(&target).is_ok()
    }

    fn real_dir_under_home(&self, relative: &Path) -> bool {
        let target = self.home_dir.join(relative);
        ensure_no_symlink_components_under(&self.home_dir, &target).is_ok()
            && std::fs::symlink_metadata(&target)
                .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.is_dir())
    }

    fn real_file_under_home(&self, relative: &Path) -> bool {
        let target = self.home_dir.join(relative);
        ensure_no_symlink_components_under(&self.home_dir, &target).is_ok()
            && std::fs::symlink_metadata(&target)
                .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.is_file())
    }

    fn detect_facts(&self) -> DetectionFacts {
        DetectionFacts {
            claude_on_path: executable::find(&self.search_paths, "claude").is_some(),
            claude_dir_exists: self.real_dir_under_home(Path::new(".claude")),
            codex_on_path: executable::find(&self.search_paths, "codex").is_some(),
            codex_dir_exists: self.real_dir_under_home(Path::new(".codex")),
            cursor_on_path: executable::find(&self.search_paths, "cursor").is_some(),
            cursor_dir_exists: self.real_dir_under_home(Path::new(".cursor")),
            windsurf_dir_exists: self.real_dir_under_home(Path::new(".codeium/windsurf")),
            opencode_on_path: executable::find(&self.search_paths, "opencode").is_some(),
            opencode_dir_exists: self.real_dir_under_home(Path::new(".config/opencode")),
            agy_on_path: executable::find(&self.search_paths, "agy").is_some(),
            antigravity_dir_exists: self.real_dir_under_home(Path::new(".gemini/config")),
            gemini_on_path: executable::find(&self.search_paths, "gemini").is_some(),
            gemini_settings_exists: self.real_file_under_home(Path::new(".gemini/settings.json")),
        }
    }
}

/// Resolve the stable `macrod` binary path on this machine (shared with `service_unit`).
pub(crate) fn stable_launcher_path() -> PathBuf {
    match SetupContext::system() {
        Ok(ctx) => ctx.stable_launcher_path(),
        Err(_) => std::env::current_exe().unwrap_or_else(|_| PathBuf::from("macrod")),
    }
}

/// Outcome for one harness during `setup-mcp`, `--status`, or `--uninstall`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HarnessOutcome {
    pub harness: McpHarness,
    pub detected: bool,
    pub state: HarnessOutcomeState,
    pub warnings: Vec<String>,
    pub manual_snippet: Option<String>,
}

/// Classification of what happened for one harness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HarnessOutcomeState {
    Configured,
    AlreadyConfigured,
    Uninstalled,
    NotPresent,
    NotDetected,
    SkippedWarning,
}

/// Aggregate result of a `setup-mcp` run.
#[derive(Debug, Clone, Default)]
pub(crate) struct SetupReport {
    pub skipped_macro_computer: bool,
    pub macrod_bin: String,
    pub outcomes: Vec<HarnessOutcome>,
}

impl SetupReport {
    /// Display names of harnesses that are currently configured after this run.
    pub(crate) fn configured_names(&self) -> Vec<&'static str> {
        self.outcomes
            .iter()
            .filter(|outcome| {
                matches!(
                    outcome.state,
                    HarnessOutcomeState::Configured | HarnessOutcomeState::AlreadyConfigured
                )
            })
            .map(|outcome| outcome.harness.display_name())
            .collect()
    }
}

/// CLI entry point for `macrod setup-mcp`.
pub(crate) fn run(options: SetupMcpOptions) -> rootcause::Result<()> {
    let ctx = SetupContext::system()?;
    let report = run_in_context(&ctx, &options)?;
    if !options.quiet || options.status {
        print!("{}", render_report(&report, &options));
    } else {
        for outcome in &report.outcomes {
            for warning in &outcome.warnings {
                eprintln!("macrod setup-mcp: {}: {warning}", outcome.harness);
            }
        }
    }
    Ok(())
}

/// Automatically run quiet idempotent MCP configuration after pairing completes.
///
/// Never runs inside hosted Macro computers (`is_macro_computer()`), when
/// `[mcp] auto_configure = false`, or when `MACROD_NO_AUTO_CONFIGURE_MCP` is truthy.
/// Never writes to stdout (safe for `macrod service` JSON protocol, `macrod mcp`
/// stdio JSON-RPC, and the TUI).
pub(crate) fn auto_configure_after_pairing(config: &Config) -> Vec<&'static str> {
    if !auto_configure_enabled(config, computer::is_macro_computer()) {
        return Vec::new();
    }
    let ctx = match SetupContext::system() {
        Ok(ctx) => ctx,
        Err(error) => {
            tracing::warn!(error = ?error, "could not resolve environment for MCP auto-configuration");
            return Vec::new();
        }
    };
    let options = SetupMcpOptions {
        quiet: true,
        ..SetupMcpOptions::default()
    };
    match run_in_context(&ctx, &options) {
        Ok(report) => {
            for outcome in &report.outcomes {
                for warning in &outcome.warnings {
                    tracing::warn!(
                        harness = %outcome.harness,
                        warning = %warning,
                        "MCP auto-configuration warning"
                    );
                }
            }
            let configured = report.configured_names();
            if !configured.is_empty() {
                tracing::info!(
                    harnesses = %configured.join(", "),
                    "auto-configured MCP harnesses after pairing"
                );
            }
            configured
        }
        Err(error) => {
            tracing::warn!(error = ?error, "MCP auto-configuration failed after pairing");
            Vec::new()
        }
    }
}

/// Whether automatic MCP configuration after pairing is permitted.
pub(crate) fn auto_configure_enabled(config: &Config, is_macro_computer: bool) -> bool {
    let env_val =
        environment::MacrodNoAutoConfigureMcp::new().and_then(|var| var.value().map(str::to_owned));
    auto_configure_enabled_with_env(config, is_macro_computer, env_val.as_deref())
}

/// Pure env-injectable gate for automatic MCP configuration (unit-tested without
/// mutating process-global environment variables).
pub(crate) fn auto_configure_enabled_with_env(
    config: &Config,
    is_macro_computer: bool,
    no_auto_configure_env: Option<&str>,
) -> bool {
    if is_macro_computer || !config.mcp.auto_configure {
        return false;
    }
    let env_disabled = no_auto_configure_env.is_some_and(|val| {
        matches!(
            val.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes"
        )
    });
    !env_disabled
}

/// Read-only list of harness display names currently configured for `macrod`
/// on this machine (used by the TUI Overview and Config views).
pub(crate) fn configured_harness_names() -> Vec<&'static str> {
    if computer::is_macro_computer() {
        return Vec::new();
    }
    let Ok(ctx) = SetupContext::system() else {
        return Vec::new();
    };
    let options = SetupMcpOptions {
        status: true,
        ..SetupMcpOptions::default()
    };
    inspect_in_context(&ctx, &options).configured_names()
}

/// Execute `setup-mcp` against an explicit [`SetupContext`].
pub(crate) fn run_in_context(
    ctx: &SetupContext,
    options: &SetupMcpOptions,
) -> rootcause::Result<SetupReport> {
    if options.status {
        return Ok(inspect_in_context(ctx, options));
    }
    if options.uninstall {
        return uninstall_in_context(ctx, options);
    }
    install_in_context(ctx, options)
}

fn target_harnesses(only: Option<&[McpHarness]>) -> Vec<McpHarness> {
    match only {
        Some(selected) if !selected.is_empty() => {
            let mut seen = BTreeSet::new();
            let mut result = Vec::new();
            for &harness in selected {
                if seen.insert(harness) {
                    result.push(harness);
                }
            }
            result
        }
        _ => McpHarness::ALL.to_vec(),
    }
}

fn inspect_in_context(ctx: &SetupContext, options: &SetupMcpOptions) -> SetupReport {
    let facts = ctx.detect_facts();
    let opencode_jsonc = ctx.opencode_jsonc_exists();
    let macrod_bin = ctx.stable_launcher_path().to_string_lossy().into_owned();
    let mut outcomes = Vec::new();

    for harness in target_harnesses(options.only.as_deref()) {
        let detected = is_harness_detected(harness, &facts);
        let config_path = ctx
            .home_dir
            .join(harness.config_relative_path(opencode_jsonc));
        let existing = match read_regular_file_if_exists_under(&ctx.home_dir, &config_path) {
            Ok(contents) => contents,
            Err(error) => {
                outcomes.push(HarnessOutcome {
                    harness,
                    detected,
                    state: HarnessOutcomeState::SkippedWarning,
                    warnings: vec![format!(
                        "could not inspect {}: {error}",
                        config_path.display()
                    )],
                    manual_snippet: None,
                });
                continue;
            }
        };
        let mut warnings = Vec::new();
        let state = match inspect_mcp_config(harness, existing.as_deref()) {
            McpConfigState::Configured { .. } => HarnessOutcomeState::AlreadyConfigured,
            McpConfigState::NotConfigured if detected => HarnessOutcomeState::NotPresent,
            McpConfigState::NotConfigured => HarnessOutcomeState::NotDetected,
            McpConfigState::Unparseable { reason } => {
                warnings.push(format!(
                    "{} could not be parsed strictly ({reason})",
                    config_path.display()
                ));
                HarnessOutcomeState::SkippedWarning
            }
        };
        outcomes.push(HarnessOutcome {
            harness,
            detected,
            state,
            warnings,
            manual_snippet: None,
        });
    }

    SetupReport {
        skipped_macro_computer: ctx.is_macro_computer,
        macrod_bin,
        outcomes,
    }
}

fn install_in_context(
    ctx: &SetupContext,
    options: &SetupMcpOptions,
) -> rootcause::Result<SetupReport> {
    let macrod_bin = ctx.stable_launcher_path().to_string_lossy().into_owned();
    if ctx.is_macro_computer && !options.force {
        return Ok(SetupReport {
            skipped_macro_computer: true,
            macrod_bin,
            outcomes: Vec::new(),
        });
    }

    let facts = ctx.detect_facts();
    let opencode_jsonc = ctx.opencode_jsonc_exists();
    let mut manifest = load_manifest(&ctx.macrod_dir, &ctx.manifest_path(), &macrod_bin);
    manifest.macrod_bin = macrod_bin.clone();

    let mut outcomes = Vec::new();
    let mut manifest_dirty = false;

    for harness in target_harnesses(options.only.as_deref()) {
        let detected = is_harness_detected(harness, &facts);
        if !detected {
            outcomes.push(HarnessOutcome {
                harness,
                detected: false,
                state: HarnessOutcomeState::NotDetected,
                warnings: Vec::new(),
                manual_snippet: None,
            });
            continue;
        }

        let config_path = ctx
            .home_dir
            .join(harness.config_relative_path(opencode_jsonc));
        let mut warnings = Vec::new();
        let mut manual_snippet = None;
        let mut any_written = false;
        let mut config_ok = false;

        match read_regular_file_if_exists_under(&ctx.home_dir, &config_path) {
            Ok(existing) => match merge_mcp_config(harness, existing.as_deref(), &macrod_bin) {
                Ok(MergeOutcome::Updated(rendered)) => {
                    if let Err(error) = write_preserving_permissions_under(
                        &ctx.home_dir,
                        &config_path,
                        rendered.as_bytes(),
                        false,
                    ) {
                        warnings.push(format!(
                            "failed to write {}: {error}",
                            config_path.display()
                        ));
                    } else {
                        any_written = true;
                        config_ok = true;
                    }
                }
                Ok(MergeOutcome::Unchanged) => {
                    config_ok = true;
                }
                Err(error) => {
                    warnings.push(format!("{}: {error}", config_path.display()));
                    manual_snippet = Some(error.snippet().to_owned());
                }
            },
            Err(error) => {
                warnings.push(format!(
                    "refused to read/update {}: {error}",
                    config_path.display()
                ));
            }
        }

        let mut recorded_commands = Vec::new();
        for cmd_spec in harness.command_files() {
            let cmd_path = ctx.home_dir.join(&cmd_spec.relative_path);
            match read_regular_file_if_exists_under(&ctx.home_dir, &cmd_path) {
                Ok(existing) => {
                    match plan_command_file_write(
                        existing.as_deref(),
                        cmd_spec.format,
                        options.force,
                    ) {
                        CommandWritePlan::Write(contents) => {
                            if let Err(error) = write_preserving_permissions_under(
                                &ctx.home_dir,
                                &cmd_path,
                                contents.as_bytes(),
                                false,
                            ) {
                                warnings.push(format!(
                                    "failed to write {}: {error}",
                                    cmd_path.display()
                                ));
                            } else {
                                any_written = true;
                                recorded_commands.push(cmd_path);
                            }
                        }
                        CommandWritePlan::Unchanged => {
                            recorded_commands.push(cmd_path);
                        }
                        CommandWritePlan::RefusedHandEdited => {
                            warnings.push(format!(
                                "skipped hand-edited {} (missing managed marker; pass --force to overwrite)",
                                cmd_path.display()
                            ));
                        }
                    }
                }
                Err(error) => {
                    warnings.push(format!(
                        "refused to read/update {}: {error}",
                        cmd_path.display()
                    ));
                }
            }
        }

        if config_ok || !recorded_commands.is_empty() {
            manifest.harnesses.insert(
                harness,
                HarnessInstallRecord {
                    config_path,
                    config_key: harness.config_key_path().to_owned(),
                    command_files: recorded_commands,
                },
            );
            manifest_dirty = true;
        }

        let state = if !config_ok {
            HarnessOutcomeState::SkippedWarning
        } else if any_written {
            HarnessOutcomeState::Configured
        } else {
            HarnessOutcomeState::AlreadyConfigured
        };

        outcomes.push(HarnessOutcome {
            harness,
            detected: true,
            state,
            warnings,
            manual_snippet,
        });
    }

    if manifest_dirty {
        save_manifest(
            &ctx.home_dir,
            &ctx.macrod_dir,
            &ctx.manifest_path(),
            &manifest,
        )?;
    }

    Ok(SetupReport {
        skipped_macro_computer: false,
        macrod_bin,
        outcomes,
    })
}

fn uninstall_in_context(
    ctx: &SetupContext,
    options: &SetupMcpOptions,
) -> rootcause::Result<SetupReport> {
    let macrod_bin = ctx.stable_launcher_path().to_string_lossy().into_owned();
    let manifest_path = ctx.manifest_path();
    let mut manifest = load_manifest(&ctx.macrod_dir, &manifest_path, &macrod_bin);
    let facts = ctx.detect_facts();
    let opencode_jsonc = ctx.opencode_jsonc_exists();

    let mut outcomes = Vec::new();
    let mut manifest_changed = false;

    for harness in target_harnesses(options.only.as_deref()) {
        let detected = is_harness_detected(harness, &facts);
        let recorded = manifest.harnesses.get(&harness).cloned();

        let mut config_paths = Vec::new();
        if let Some(record) = &recorded {
            config_paths.push(record.config_path.clone());
        }
        let canonical_config = ctx
            .home_dir
            .join(harness.config_relative_path(opencode_jsonc));
        if !config_paths.contains(&canonical_config) {
            config_paths.push(canonical_config);
        }
        // For OpenCode, also check the alternate .json/.jsonc filename if it exists.
        if harness == McpHarness::OpenCode {
            let alt = ctx
                .home_dir
                .join(harness.config_relative_path(!opencode_jsonc));
            if !config_paths.contains(&alt) {
                config_paths.push(alt);
            }
        }

        let mut warnings = Vec::new();
        let mut removed_anything = false;
        let mut config_removal_failed = false;

        for config_path in config_paths {
            match read_regular_file_if_exists_under(&ctx.home_dir, &config_path) {
                Ok(Some(existing)) => match remove_mcp_config(harness, &existing) {
                    Ok(RemoveOutcome::Removed(updated)) => {
                        if let Err(error) = write_preserving_permissions_under(
                            &ctx.home_dir,
                            &config_path,
                            updated.as_bytes(),
                            false,
                        ) {
                            config_removal_failed = true;
                            warnings.push(format!(
                                "failed to update {}: {error}",
                                config_path.display()
                            ));
                        } else {
                            removed_anything = true;
                        }
                    }
                    Ok(RemoveOutcome::NotPresent) => {}
                    Err(error) => {
                        config_removal_failed = true;
                        warnings.push(format!("{}: {error}", config_path.display()));
                    }
                },
                Ok(None) => {}
                Err(error) => {
                    config_removal_failed = true;
                    warnings.push(format!(
                        "refused to read/update {}: {error}",
                        config_path.display()
                    ));
                }
            }
        }

        let mut command_removal_failed = false;
        for cmd_spec in harness.command_files() {
            let cmd_path = ctx.home_dir.join(&cmd_spec.relative_path);
            match read_regular_file_if_exists_under(&ctx.home_dir, &cmd_path) {
                Ok(existing) => {
                    match plan_command_file_remove(existing.as_deref(), cmd_spec.format) {
                        CommandRemovePlan::Remove => {
                            match remove_regular_file_under(&ctx.home_dir, &cmd_path) {
                                Ok(true) => removed_anything = true,
                                Ok(false) => {}
                                Err(error) => {
                                    command_removal_failed = true;
                                    warnings.push(format!(
                                        "failed to remove {}: {error}",
                                        cmd_path.display()
                                    ));
                                }
                            }
                        }
                        CommandRemovePlan::SkipHandEdited => {
                            warnings.push(format!(
                                "kept hand-edited {} (missing managed marker)",
                                cmd_path.display()
                            ));
                        }
                        CommandRemovePlan::NotPresent => {}
                    }
                }
                Err(error) => {
                    command_removal_failed = true;
                    warnings.push(format!(
                        "refused to inspect/remove {}: {error}",
                        cmd_path.display()
                    ));
                }
            }
        }

        // Only drop the manifest entry once config and managed command removal
        // succeeded without errors (keeping hand-edited user files does not block cleanup).
        if !config_removal_failed
            && !command_removal_failed
            && manifest.harnesses.remove(&harness).is_some()
        {
            manifest_changed = true;
        }

        let state = if removed_anything {
            HarnessOutcomeState::Uninstalled
        } else if !warnings.is_empty() {
            HarnessOutcomeState::SkippedWarning
        } else {
            HarnessOutcomeState::NotPresent
        };

        outcomes.push(HarnessOutcome {
            harness,
            detected,
            state,
            warnings,
            manual_snippet: None,
        });
    }

    if manifest_changed {
        if manifest.harnesses.is_empty() {
            let _ = remove_regular_file_under(&ctx.macrod_dir, &manifest_path);
        } else {
            save_manifest(&ctx.home_dir, &ctx.macrod_dir, &manifest_path, &manifest)?;
        }
    }

    Ok(SetupReport {
        skipped_macro_computer: false,
        macrod_bin,
        outcomes,
    })
}

fn load_manifest(macrod_dir: &Path, path: &Path, macrod_bin: &str) -> McpInstallManifest {
    read_regular_file_if_exists_under(macrod_dir, path)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<McpInstallManifest>(&raw).ok())
        .unwrap_or_else(|| McpInstallManifest::new(macrod_bin))
}

fn save_manifest(
    home_dir: &Path,
    macrod_dir: &Path,
    path: &Path,
    manifest: &McpInstallManifest,
) -> rootcause::Result<()> {
    let mut rendered = serde_json::to_string_pretty(manifest)
        .context("failed to serialize MCP install manifest")?;
    rendered.push('\n');
    let root = if path.starts_with(home_dir) {
        home_dir
    } else {
        macrod_dir
    };
    write_preserving_permissions_under(root, path, rendered.as_bytes(), true).context(format!(
        "failed to write MCP manifest at {}",
        path.display()
    ))?;
    Ok(())
}

fn render_report(report: &SetupReport, options: &SetupMcpOptions) -> String {
    let mut out = String::new();
    if report.skipped_macro_computer && !options.status && !options.uninstall {
        out.push_str("Skipped MCP auto-configuration on hosted Macro computer.\n");
        return out;
    }
    if options.status {
        out.push_str(&format!("Launcher: {}\n", report.macrod_bin));
    }

    for outcome in &report.outcomes {
        let label = match outcome.state {
            HarnessOutcomeState::Configured => "configured",
            HarnessOutcomeState::AlreadyConfigured if options.status => "configured",
            HarnessOutcomeState::AlreadyConfigured => "already configured",
            HarnessOutcomeState::Uninstalled => "uninstalled",
            HarnessOutcomeState::NotPresent if options.status => "not configured",
            HarnessOutcomeState::NotPresent => "not configured",
            HarnessOutcomeState::NotDetected => "not detected",
            HarnessOutcomeState::SkippedWarning => "skipped (warning)",
        };
        if !options.status
            && !options.uninstall
            && outcome.state == HarnessOutcomeState::NotDetected
            && options.only.is_none()
        {
            continue;
        }
        out.push_str(&format!("{:<14} {label}\n", outcome.harness.display_name()));
        for warning in &outcome.warnings {
            out.push_str(&format!("  warning: {warning}\n"));
        }
        if let Some(snippet) = &outcome.manual_snippet {
            out.push_str("  manual snippet:\n");
            for line in snippet.lines() {
                out.push_str(&format!("    {line}\n"));
            }
        }
    }

    if out.is_empty() && !options.status && !options.uninstall {
        out.push_str("No supported coding harnesses detected.\n");
    }
    out
}

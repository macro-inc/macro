use std::path::{Path, PathBuf};

use macrod_core::setup_mcp::{
    CommandFormat, MARKDOWN_MANAGED_MARKER, McpHarness, McpInstallManifest, TOML_MANAGED_MARKER,
};
use serde_json::Value;

use super::*;

fn temp_context(root: &Path) -> SetupContext {
    let home_dir = root.join("home");
    let macrod_dir = home_dir.join(".macrod");
    std::fs::create_dir_all(&home_dir).unwrap();
    let stable_bin = home_dir.join(".local").join("bin").join("macrod");
    std::fs::create_dir_all(stable_bin.parent().unwrap()).unwrap();
    std::fs::write(&stable_bin, b"#!/bin/sh\n").unwrap();
    SetupContext {
        home_dir,
        macrod_dir,
        search_paths: Vec::new(),
        current_exe: Some(PathBuf::from("/opt/custom/macrod")),
        windows_local_app_data: None,
        is_windows: false,
        is_macro_computer: false,
    }
}

#[test]
fn only_detected_harnesses_are_configured_and_uninstalled_tools_are_never_created() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = temp_context(dir.path());

    // Simulate ONLY Claude Code and Codex installed on this machine.
    std::fs::create_dir_all(ctx.home_dir.join(".claude")).unwrap();
    std::fs::create_dir_all(ctx.home_dir.join(".codex")).unwrap();
    std::fs::write(
        ctx.home_dir.join(".claude.json"),
        r#"{
  "theme": "dark",
  "mcpServers": {
    "existing": { "command": "foo", "args": [] }
  }
}
"#,
    )
    .unwrap();
    std::fs::write(
        ctx.home_dir.join(".codex/config.toml"),
        "# User Codex comment\nmodel = \"o3\"\n\n[mcp_servers.other]\ncommand = \"other\"\n",
    )
    .unwrap();

    let report = run_in_context(&ctx, &SetupMcpOptions::default()).unwrap();
    assert_eq!(report.configured_names(), vec!["Claude Code", "Codex"]);

    // Uninstalled harnesses MUST NOT have directories or files created!
    assert!(!ctx.home_dir.join(".cursor").exists());
    assert!(!ctx.home_dir.join(".codeium").exists());
    assert!(!ctx.home_dir.join(".config/opencode").exists());
    assert!(!ctx.home_dir.join(".gemini").exists());

    // Claude Code config preserves siblings and uses stable launcher path.
    let expected_bin = ctx
        .home_dir
        .join(".local/bin/macrod")
        .to_string_lossy()
        .into_owned();
    let claude_json: Value =
        serde_json::from_str(&std::fs::read_to_string(ctx.home_dir.join(".claude.json")).unwrap())
            .unwrap();
    assert_eq!(claude_json["theme"], "dark");
    assert_eq!(claude_json["mcpServers"]["existing"]["command"], "foo");
    assert_eq!(
        claude_json["mcpServers"]["macrod"],
        serde_json::json!({
            "type": "stdio",
            "command": expected_bin,
            "args": ["mcp"],
        })
    );
    let claude_skill =
        std::fs::read_to_string(ctx.home_dir.join(".claude/skills/macro-rc/SKILL.md")).unwrap();
    assert!(claude_skill.starts_with("---\n"));
    assert!(claude_skill.contains(MARKDOWN_MANAGED_MARKER));
    assert!(macrod_core::setup_mcp::has_managed_marker(
        &claude_skill,
        CommandFormat::Markdown
    ));

    // Codex TOML preserves comments & sibling table and installs both prompt and skill.
    let codex_toml = std::fs::read_to_string(ctx.home_dir.join(".codex/config.toml")).unwrap();
    assert!(codex_toml.contains("# User Codex comment"));
    assert!(codex_toml.contains("[mcp_servers.other]"));
    assert!(codex_toml.contains("[mcp_servers.macrod]"));
    assert!(codex_toml.contains(&expected_bin));
    let codex_prompt =
        std::fs::read_to_string(ctx.home_dir.join(".codex/prompts/macro-rc.md")).unwrap();
    assert!(codex_prompt.starts_with("---\n"));
    assert!(codex_prompt.contains(MARKDOWN_MANAGED_MARKER));
    let codex_skill =
        std::fs::read_to_string(ctx.home_dir.join(".codex/skills/macro-rc/SKILL.md")).unwrap();
    assert!(codex_skill.starts_with("---\n"));
    assert!(codex_skill.contains(MARKDOWN_MANAGED_MARKER));

    // Manifest tracks Claude Code and Codex.
    let manifest: McpInstallManifest = serde_json::from_str(
        &std::fs::read_to_string(ctx.macrod_dir.join(MANIFEST_FILENAME)).unwrap(),
    )
    .unwrap();
    assert!(manifest.harnesses.contains_key(&McpHarness::ClaudeCode));
    assert!(manifest.harnesses.contains_key(&McpHarness::Codex));
    assert_eq!(manifest.harnesses.len(), 2);

    // Second run is strictly idempotent.
    let second = run_in_context(&ctx, &SetupMcpOptions::default()).unwrap();
    assert!(
        second
            .outcomes
            .iter()
            .filter(|o| o.detected)
            .all(|o| o.state == HarnessOutcomeState::AlreadyConfigured)
    );
    assert_eq!(
        std::fs::read_to_string(ctx.home_dir.join(".codex/config.toml")).unwrap(),
        codex_toml
    );

    // Selective uninstall (--only claude) removes only Claude Code and keeps Codex intact.
    let uninstall_claude = run_in_context(
        &ctx,
        &SetupMcpOptions {
            uninstall: true,
            only: Some(vec![McpHarness::ClaudeCode]),
            ..SetupMcpOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        uninstall_claude.outcomes[0].state,
        HarnessOutcomeState::Uninstalled
    );
    let claude_after: Value =
        serde_json::from_str(&std::fs::read_to_string(ctx.home_dir.join(".claude.json")).unwrap())
            .unwrap();
    assert_eq!(claude_after["theme"], "dark");
    assert_eq!(claude_after["mcpServers"]["existing"]["command"], "foo");
    assert!(claude_after["mcpServers"].get("macrod").is_none());
    assert!(
        !ctx.home_dir
            .join(".claude/skills/macro-rc/SKILL.md")
            .exists()
    );
    assert!(ctx.home_dir.join(".codex/prompts/macro-rc.md").exists());

    // Full uninstall removes Codex and deletes empty manifest.
    let _ = run_in_context(
        &ctx,
        &SetupMcpOptions {
            uninstall: true,
            ..SetupMcpOptions::default()
        },
    )
    .unwrap();
    let codex_after = std::fs::read_to_string(ctx.home_dir.join(".codex/config.toml")).unwrap();
    assert!(codex_after.contains("# User Codex comment"));
    assert!(codex_after.contains("[mcp_servers.other]"));
    assert!(!codex_after.contains("macrod"));
    assert!(!ctx.home_dir.join(".codex/prompts/macro-rc.md").exists());
    assert!(
        !ctx.home_dir
            .join(".codex/skills/macro-rc/SKILL.md")
            .exists()
    );
    assert!(!ctx.macrod_dir.join(MANIFEST_FILENAME).exists());
}

#[test]
fn all_seven_harnesses_round_trip_install_status_and_uninstall() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = temp_context(dir.path());

    // Make all 7 harnesses detected.
    std::fs::create_dir_all(ctx.home_dir.join(".claude")).unwrap();
    std::fs::create_dir_all(ctx.home_dir.join(".codex")).unwrap();
    std::fs::create_dir_all(ctx.home_dir.join(".cursor")).unwrap();
    std::fs::create_dir_all(ctx.home_dir.join(".codeium/windsurf")).unwrap();
    std::fs::create_dir_all(ctx.home_dir.join(".config/opencode")).unwrap();
    std::fs::create_dir_all(ctx.home_dir.join(".gemini/config")).unwrap();
    std::fs::write(ctx.home_dir.join(".gemini/settings.json"), "{}\n").unwrap();

    let installed = run_in_context(&ctx, &SetupMcpOptions::default()).unwrap();
    assert_eq!(installed.configured_names().len(), 7);

    // Verify Gemini CLI macro-rc.toml marker & format.
    let gemini_cmd =
        std::fs::read_to_string(ctx.home_dir.join(".gemini/commands/macro-rc.toml")).unwrap();
    assert!(gemini_cmd.starts_with(TOML_MANAGED_MARKER));
    assert!(macrod_core::setup_mcp::has_managed_marker(
        &gemini_cmd,
        CommandFormat::Toml
    ));

    // Verify OpenCode uses `mcp.macrod` with `type = local`, `command = [bin, "mcp"]`, `enabled = true`.
    let opencode_json: Value = serde_json::from_str(
        &std::fs::read_to_string(ctx.home_dir.join(".config/opencode/opencode.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(opencode_json["mcp"]["macrod"]["type"], "local");
    assert_eq!(opencode_json["mcp"]["macrod"]["enabled"], true);
    assert_eq!(opencode_json["mcp"]["macrod"]["command"][1], "mcp");

    // Verify status is read-only and reports all 7 configured.
    let status = run_in_context(
        &ctx,
        &SetupMcpOptions {
            status: true,
            ..SetupMcpOptions::default()
        },
    )
    .unwrap();
    assert_eq!(status.configured_names().len(), 7);

    // Uninstall all 7 cleanly.
    let uninstalled = run_in_context(
        &ctx,
        &SetupMcpOptions {
            uninstall: true,
            ..SetupMcpOptions::default()
        },
    )
    .unwrap();
    assert!(
        uninstalled
            .outcomes
            .iter()
            .all(|o| o.state == HarnessOutcomeState::Uninstalled)
    );
    let status_after = run_in_context(
        &ctx,
        &SetupMcpOptions {
            status: true,
            ..SetupMcpOptions::default()
        },
    )
    .unwrap();
    assert!(status_after.configured_names().is_empty());
}

#[test]
fn opencode_jsonc_with_comments_and_corrupt_files_are_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = temp_context(dir.path());

    std::fs::create_dir_all(ctx.home_dir.join(".config/opencode")).unwrap();
    let jsonc_path = ctx.home_dir.join(".config/opencode/opencode.jsonc");
    let jsonc_original = "{\n  // keep my comment\n  \"mcp\": {},\n}\n";
    std::fs::write(&jsonc_path, jsonc_original).unwrap();

    std::fs::create_dir_all(ctx.home_dir.join(".cursor")).unwrap();
    let cursor_path = ctx.home_dir.join(".cursor/mcp.json");
    let corrupt_original = "{ broken json";
    std::fs::write(&cursor_path, corrupt_original).unwrap();

    let report = run_in_context(&ctx, &SetupMcpOptions::default()).unwrap();

    // Neither file may be overwritten, and no competing opencode.json may be created!
    assert_eq!(
        std::fs::read_to_string(&jsonc_path).unwrap(),
        jsonc_original
    );
    assert!(!ctx.home_dir.join(".config/opencode/opencode.json").exists());
    assert_eq!(
        std::fs::read_to_string(&cursor_path).unwrap(),
        corrupt_original
    );

    let opencode = report
        .outcomes
        .iter()
        .find(|o| o.harness == McpHarness::OpenCode)
        .unwrap();
    assert_eq!(opencode.state, HarnessOutcomeState::SkippedWarning);
    assert!(!opencode.warnings.is_empty());
    assert!(
        opencode
            .manual_snippet
            .as_deref()
            .is_some_and(|s| s.contains("\"mcp\""))
    );

    let cursor = report
        .outcomes
        .iter()
        .find(|o| o.harness == McpHarness::Cursor)
        .unwrap();
    assert_eq!(cursor.state, HarnessOutcomeState::SkippedWarning);
    assert!(
        cursor
            .manual_snippet
            .as_deref()
            .is_some_and(|s| s.contains("\"mcpServers\""))
    );
}

#[test]
fn hand_edited_macro_rc_file_is_preserved_without_force_and_skipped_on_uninstall() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = temp_context(dir.path());

    std::fs::create_dir_all(ctx.home_dir.join(".cursor/commands")).unwrap();
    let cmd_path = ctx.home_dir.join(".cursor/commands/macro-rc.md");
    let custom_body = "# Hand-edited user command\nDo not touch.\n";
    std::fs::write(&cmd_path, custom_body).unwrap();

    // Without --force: MCP config is updated, but hand-edited command file stays intact.
    let report = run_in_context(&ctx, &SetupMcpOptions::default()).unwrap();
    assert_eq!(std::fs::read_to_string(&cmd_path).unwrap(), custom_body);
    let cursor = report
        .outcomes
        .iter()
        .find(|o| o.harness == McpHarness::Cursor)
        .unwrap();
    assert!(
        cursor
            .warnings
            .iter()
            .any(|w| w.contains("hand-edited") && w.contains("--force"))
    );

    // Uninstall also leaves the hand-edited file intact.
    let _ = run_in_context(
        &ctx,
        &SetupMcpOptions {
            uninstall: true,
            ..SetupMcpOptions::default()
        },
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(&cmd_path).unwrap(), custom_body);

    // With --force: overwrites with managed file (YAML frontmatter at line 1).
    let _ = run_in_context(
        &ctx,
        &SetupMcpOptions {
            force: true,
            ..SetupMcpOptions::default()
        },
    )
    .unwrap();
    let overwritten = std::fs::read_to_string(&cmd_path).unwrap();
    assert!(overwritten.starts_with("---\n"));
    assert!(macrod_core::setup_mcp::has_managed_marker(
        &overwritten,
        CommandFormat::Markdown
    ));
}

#[test]
fn macro_computer_and_env_var_opt_out_skip_auto_configure() {
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = temp_context(dir.path());
    ctx.is_macro_computer = true;
    std::fs::create_dir_all(ctx.home_dir.join(".claude")).unwrap();

    let report = run_in_context(&ctx, &SetupMcpOptions::default()).unwrap();
    assert!(report.skipped_macro_computer);
    assert!(!ctx.home_dir.join(".claude.json").exists());
    assert!(
        !ctx.home_dir
            .join(".claude/skills/macro-rc/SKILL.md")
            .exists()
    );

    let cfg: Config = toml::from_str(
        r#"
[workspace]
path = "/tmp"
"#,
    )
    .unwrap();
    assert!(cfg.mcp.auto_configure);
    assert!(auto_configure_enabled_with_env(&cfg, false, None));
    assert!(auto_configure_enabled_with_env(&cfg, false, Some("0")));
    assert!(auto_configure_enabled_with_env(&cfg, false, Some("false")));
    assert!(!auto_configure_enabled_with_env(&cfg, true, None));
    for truthy in ["1", "true", "TRUE", "True", "yes", "YES", " Yes "] {
        assert!(
            !auto_configure_enabled_with_env(&cfg, false, Some(truthy)),
            "MACROD_NO_AUTO_CONFIGURE_MCP={truthy} must disable auto-configure"
        );
    }

    let opt_out: Config = toml::from_str(
        r#"
[workspace]
path = "/tmp"

[mcp]
auto_configure = false
"#,
    )
    .unwrap();
    assert!(!auto_configure_enabled_with_env(&opt_out, false, None));
}

#[test]
fn failed_uninstall_on_corrupt_config_retains_manifest_entry() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = temp_context(dir.path());
    std::fs::create_dir_all(ctx.home_dir.join(".cursor")).unwrap();

    let _ = run_in_context(&ctx, &SetupMcpOptions::default()).unwrap();
    assert!(ctx.macrod_dir.join(MANIFEST_FILENAME).is_file());

    // Corrupt cursor config before uninstall: uninstall must warn AND retain manifest entry.
    std::fs::write(ctx.home_dir.join(".cursor/mcp.json"), "{ corrupt").unwrap();
    let report = run_in_context(
        &ctx,
        &SetupMcpOptions {
            uninstall: true,
            ..SetupMcpOptions::default()
        },
    )
    .unwrap();
    let cursor = report
        .outcomes
        .iter()
        .find(|o| o.harness == McpHarness::Cursor)
        .unwrap();
    assert!(!cursor.warnings.is_empty());

    let manifest: McpInstallManifest = serde_json::from_str(
        &std::fs::read_to_string(ctx.macrod_dir.join(MANIFEST_FILENAME)).unwrap(),
    )
    .unwrap();
    assert!(
        manifest.harnesses.contains_key(&McpHarness::Cursor),
        "manifest must retain harness when config removal fails"
    );
}

#[cfg(unix)]
#[test]
fn atomic_write_preserves_existing_permissions_sets_owner_only_for_new_and_refuses_symlinks() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let ctx = temp_context(dir.path());
    std::fs::create_dir_all(ctx.home_dir.join(".claude")).unwrap();
    std::fs::create_dir_all(ctx.home_dir.join(".cursor")).unwrap();

    // Existing file with 0640 must retain 0640 after merge.
    let claude_path = ctx.home_dir.join(".claude.json");
    std::fs::write(&claude_path, "{}\n").unwrap();
    std::fs::set_permissions(&claude_path, std::fs::Permissions::from_mode(0o640)).unwrap();

    // Symlink target outside home must be refused without touching target.
    let target = dir.path().join("outside-target.json");
    std::fs::write(&target, "{\"untouched\": true}\n").unwrap();
    let cursor_symlink = ctx.home_dir.join(".cursor/mcp.json");
    std::os::unix::fs::symlink(&target, &cursor_symlink).unwrap();

    let report = run_in_context(&ctx, &SetupMcpOptions::default()).unwrap();

    let claude_mode = std::fs::metadata(&claude_path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(
        claude_mode, 0o640,
        "existing file permissions must be preserved"
    );

    // Newly created skill file gets owner-only 0600 permissions, and ~/.macrod is 0700.
    let skill_mode = std::fs::metadata(ctx.home_dir.join(".claude/skills/macro-rc/SKILL.md"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(skill_mode, 0o600, "newly created file must be 0600");

    let macrod_dir_mode = std::fs::metadata(&ctx.macrod_dir)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(macrod_dir_mode, 0o700, "~/.macrod must be created 0700");

    // Symlink target MUST remain untouched and warning emitted.
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "{\"untouched\": true}\n"
    );
    let cursor = report
        .outcomes
        .iter()
        .find(|o| o.harness == McpHarness::Cursor)
        .unwrap();
    assert_eq!(cursor.state, HarnessOutcomeState::SkippedWarning);
    assert!(cursor.warnings.iter().any(|w| w.contains("symlink")));
}

#[cfg(unix)]
#[test]
fn parent_directory_symlinks_under_home_are_rejected_on_detect_read_write_and_remove() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = temp_context(dir.path());

    // Case 1: ~/.cursor is a symlink to an outside directory.
    let outside_cursor = dir.path().join("outside-cursor");
    std::fs::create_dir_all(&outside_cursor).unwrap();
    std::fs::write(outside_cursor.join("mcp.json"), "{\"sentinel\": 1}\n").unwrap();
    std::os::unix::fs::symlink(&outside_cursor, ctx.home_dir.join(".cursor")).unwrap();

    // Case 2: ~/.claude is a real dir, but ~/.claude/skills is a symlink to an outside directory.
    let outside_skills = dir.path().join("outside-skills");
    std::fs::create_dir_all(&outside_skills).unwrap();
    std::fs::create_dir_all(ctx.home_dir.join(".claude")).unwrap();
    std::os::unix::fs::symlink(&outside_skills, ctx.home_dir.join(".claude/skills")).unwrap();

    let report = run_in_context(&ctx, &SetupMcpOptions::default()).unwrap();

    // Symlinked ~/.cursor must NOT be detected or modified.
    let cursor = report
        .outcomes
        .iter()
        .find(|o| o.harness == McpHarness::Cursor)
        .unwrap();
    assert!(!cursor.detected);
    assert_eq!(
        std::fs::read_to_string(outside_cursor.join("mcp.json")).unwrap(),
        "{\"sentinel\": 1}\n"
    );

    // Claude Code's symlinked skills subdir must be refused without creating anything in outside_skills.
    let claude = report
        .outcomes
        .iter()
        .find(|o| o.harness == McpHarness::ClaudeCode)
        .unwrap();
    assert!(claude.warnings.iter().any(|w| w.contains("symlink")));
    assert!(!outside_skills.join("macro-rc").exists());

    // Uninstall also refuses to traverse symlinked ~/.cursor or ~/.claude/skills.
    let managed = macrod_core::setup_mcp::render_macro_rc(CommandFormat::Markdown);
    std::fs::create_dir_all(outside_skills.join("macro-rc")).unwrap();
    std::fs::write(outside_skills.join("macro-rc/SKILL.md"), managed).unwrap();
    let _ = run_in_context(
        &ctx,
        &SetupMcpOptions {
            uninstall: true,
            ..SetupMcpOptions::default()
        },
    )
    .unwrap();
    assert!(
        outside_skills.join("macro-rc/SKILL.md").exists(),
        "uninstall must never delete files through a parent directory symlink"
    );
    assert_eq!(
        std::fs::read_to_string(outside_cursor.join("mcp.json")).unwrap(),
        "{\"sentinel\": 1}\n"
    );
}

use std::path::PathBuf;

use super::*;

const UNIX_BIN: &str = "/home/user/.local/bin/macrod";

#[test]
fn claude_code_merge_preserves_siblings_is_idempotent_and_uninstalls_cleanly() {
    let existing = r#"{
  "numStartups": 42,
  "mcpServers": {
    "github": {
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-github"]
    }
  }
}
"#;

    let MergeOutcome::Updated(merged) =
        merge_mcp_config(McpHarness::ClaudeCode, Some(existing), UNIX_BIN).expect("merge ok")
    else {
        panic!("expected Updated");
    };

    let parsed: Value = serde_json::from_str(&merged).expect("valid json");
    assert_eq!(parsed["numStartups"], 42);
    assert_eq!(parsed["mcpServers"]["github"]["command"], "npx");
    assert_eq!(
        parsed["mcpServers"]["macrod"],
        serde_json::json!({
            "type": "stdio",
            "command": UNIX_BIN,
            "args": ["mcp"],
        })
    );

    // Second merge is a strict no-op (idempotent).
    assert_eq!(
        merge_mcp_config(McpHarness::ClaudeCode, Some(&merged), UNIX_BIN).expect("second merge"),
        MergeOutcome::Unchanged
    );

    // Inspect reports configured.
    assert_eq!(
        inspect_mcp_config(McpHarness::ClaudeCode, Some(&merged)),
        McpConfigState::Configured {
            command: UNIX_BIN.to_owned(),
        }
    );

    // Uninstall removes ONLY `macrod`, preserving `github` and `numStartups`.
    let RemoveOutcome::Removed(after_uninstall) =
        remove_mcp_config(McpHarness::ClaudeCode, &merged).expect("remove ok")
    else {
        panic!("expected Removed");
    };
    let restored: Value = serde_json::from_str(&after_uninstall).expect("valid json");
    assert_eq!(restored["numStartups"], 42);
    assert_eq!(restored["mcpServers"]["github"]["command"], "npx");
    assert!(restored["mcpServers"].get("macrod").is_none());

    // Second uninstall reports NotPresent.
    assert_eq!(
        remove_mcp_config(McpHarness::ClaudeCode, &after_uninstall).expect("second remove"),
        RemoveOutcome::NotPresent
    );
}

#[test]
fn codex_toml_merge_preserves_comments_key_order_and_unrelated_tables() {
    let existing = "\
# Top-level user comment
model = \"o3\"
approval_policy = \"on-request\"

# Existing server comment
[mcp_servers.docs]
command = \"docs-mcp\"
args = [\"serve\"]

[profiles.fast]
# Fast profile comment
model = \"o4-mini\"
";

    let MergeOutcome::Updated(merged) =
        merge_mcp_config(McpHarness::Codex, Some(existing), UNIX_BIN).expect("merge ok")
    else {
        panic!("expected Updated");
    };

    assert!(merged.contains("# Top-level user comment"));
    assert!(merged.contains("# Existing server comment"));
    assert!(merged.contains("# Fast profile comment"));
    assert!(merged.contains("[mcp_servers.docs]"));
    assert!(merged.contains("[profiles.fast]"));
    assert!(merged.contains("[mcp_servers.macrod]"));
    assert!(merged.contains(&format!("command = \"{UNIX_BIN}\"")));
    assert!(merged.contains("args = [\"mcp\"]"));

    // Key order preserved: model appears before [mcp_servers.docs], which appears before [profiles.fast].
    let model_pos = merged.find("model = \"o3\"").unwrap();
    let docs_pos = merged.find("[mcp_servers.docs]").unwrap();
    let fast_pos = merged.find("[profiles.fast]").unwrap();
    assert!(model_pos < docs_pos && docs_pos < fast_pos);

    // Idempotent second run.
    assert_eq!(
        merge_mcp_config(McpHarness::Codex, Some(&merged), UNIX_BIN).expect("second merge"),
        MergeOutcome::Unchanged
    );

    // Uninstall removes only [mcp_servers.macrod] and keeps comments + sibling tables intact.
    let RemoveOutcome::Removed(after_uninstall) =
        remove_mcp_config(McpHarness::Codex, &merged).expect("remove ok")
    else {
        panic!("expected Removed");
    };
    assert!(after_uninstall.contains("# Top-level user comment"));
    assert!(after_uninstall.contains("# Existing server comment"));
    assert!(after_uninstall.contains("[mcp_servers.docs]"));
    assert!(after_uninstall.contains("[profiles.fast]"));
    assert!(!after_uninstall.contains("macrod"));
}

#[test]
fn codex_toml_fresh_install_and_uninstall_leaves_no_dangling_mcp_servers_header() {
    let existing = "# Fresh Codex config\nmodel = \"o3\"\n";
    let MergeOutcome::Updated(merged) =
        merge_mcp_config(McpHarness::Codex, Some(existing), UNIX_BIN).expect("merge ok")
    else {
        panic!("expected Updated");
    };
    assert!(merged.contains("[mcp_servers.macrod]"));
    // Implicit parent should not emit a standalone empty `[mcp_servers]` header.
    assert!(!merged.contains("\n[mcp_servers]\n"));

    let RemoveOutcome::Removed(restored) =
        remove_mcp_config(McpHarness::Codex, &merged).expect("remove ok")
    else {
        panic!("expected Removed");
    };
    assert!(restored.contains("# Fresh Codex config"));
    assert!(restored.contains("model = \"o3\""));
    assert!(!restored.contains("mcp_servers"));
}

#[test]
fn all_seven_harnesses_produce_exact_schemas_and_paths() {
    for &harness in McpHarness::ALL {
        let MergeOutcome::Updated(rendered) =
            merge_mcp_config(harness, None, UNIX_BIN).expect("fresh merge")
        else {
            panic!("expected Updated for {harness}");
        };

        assert_eq!(
            merge_mcp_config(harness, Some(&rendered), UNIX_BIN).expect("idempotent merge"),
            MergeOutcome::Unchanged,
            "second merge for {harness} must be Unchanged"
        );
        assert_eq!(
            inspect_mcp_config(harness, Some(&rendered)),
            McpConfigState::Configured {
                command: UNIX_BIN.to_owned(),
            }
        );

        match harness {
            McpHarness::ClaudeCode => {
                assert_eq!(
                    harness.config_relative_path(false),
                    PathBuf::from(".claude.json")
                );
                let v: Value = serde_json::from_str(&rendered).unwrap();
                assert_eq!(
                    v["mcpServers"]["macrod"],
                    serde_json::json!({"type": "stdio", "command": UNIX_BIN, "args": ["mcp"]})
                );
                assert_eq!(harness.command_files().len(), 1);
                assert_eq!(
                    harness.command_files()[0].relative_path,
                    PathBuf::from(".claude/skills/macro-rc/SKILL.md")
                );
            }
            McpHarness::Codex => {
                assert_eq!(
                    harness.config_relative_path(false),
                    PathBuf::from(".codex/config.toml")
                );
                assert_eq!(harness.command_files().len(), 2);
                assert_eq!(
                    harness.command_files()[0].relative_path,
                    PathBuf::from(".codex/prompts/macro-rc.md")
                );
                assert_eq!(
                    harness.command_files()[1].relative_path,
                    PathBuf::from(".codex/skills/macro-rc/SKILL.md")
                );
            }
            McpHarness::Cursor => {
                assert_eq!(
                    harness.config_relative_path(false),
                    PathBuf::from(".cursor/mcp.json")
                );
                let v: Value = serde_json::from_str(&rendered).unwrap();
                assert_eq!(
                    v["mcpServers"]["macrod"],
                    serde_json::json!({"command": UNIX_BIN, "args": ["mcp"]})
                );
                assert_eq!(
                    harness.command_files()[0].relative_path,
                    PathBuf::from(".cursor/commands/macro-rc.md")
                );
            }
            McpHarness::Windsurf => {
                assert_eq!(
                    harness.config_relative_path(false),
                    PathBuf::from(".codeium/windsurf/mcp_config.json")
                );
                let v: Value = serde_json::from_str(&rendered).unwrap();
                assert_eq!(
                    v["mcpServers"]["macrod"],
                    serde_json::json!({"command": UNIX_BIN, "args": ["mcp"]})
                );
                assert_eq!(
                    harness.command_files()[0].relative_path,
                    PathBuf::from(".codeium/windsurf/global_workflows/macro-rc.md")
                );
            }
            McpHarness::OpenCode => {
                assert_eq!(
                    harness.config_relative_path(false),
                    PathBuf::from(".config/opencode/opencode.json")
                );
                assert_eq!(
                    harness.config_relative_path(true),
                    PathBuf::from(".config/opencode/opencode.jsonc")
                );
                let v: Value = serde_json::from_str(&rendered).unwrap();
                assert_eq!(
                    v["mcp"]["macrod"],
                    serde_json::json!({
                        "type": "local",
                        "command": [UNIX_BIN, "mcp"],
                        "enabled": true,
                    })
                );
                assert_eq!(
                    harness.command_files()[0].relative_path,
                    PathBuf::from(".config/opencode/commands/macro-rc.md")
                );
            }
            McpHarness::Antigravity => {
                assert_eq!(
                    harness.config_relative_path(false),
                    PathBuf::from(".gemini/config/mcp_config.json")
                );
                let v: Value = serde_json::from_str(&rendered).unwrap();
                assert_eq!(
                    v["mcpServers"]["macrod"],
                    serde_json::json!({"command": UNIX_BIN, "args": ["mcp"]})
                );
                assert_eq!(
                    harness.command_files()[0].relative_path,
                    PathBuf::from(".gemini/config/skills/macro-rc/SKILL.md")
                );
            }
            McpHarness::GeminiCli => {
                assert_eq!(
                    harness.config_relative_path(false),
                    PathBuf::from(".gemini/settings.json")
                );
                let v: Value = serde_json::from_str(&rendered).unwrap();
                assert_eq!(
                    v["mcpServers"]["macrod"],
                    serde_json::json!({"command": UNIX_BIN, "args": ["mcp"]})
                );
                assert_eq!(
                    harness.command_files()[0].relative_path,
                    PathBuf::from(".gemini/commands/macro-rc.toml")
                );
                assert_eq!(harness.command_files()[0].format, CommandFormat::Toml);
            }
        }
    }
}

#[test]
fn corrupt_json_jsonc_with_comments_and_corrupt_toml_are_refused_with_snippet() {
    let jsonc = r#"{
  // user comment in opencode.jsonc
  "mcp": {
    "existing": { "type": "local", "command": ["foo"], "enabled": true, },
  }
}"#;
    let err = merge_mcp_config(McpHarness::OpenCode, Some(jsonc), UNIX_BIN)
        .expect_err("JSONC with comments must be refused");
    assert!(matches!(err, ConfigMergeError::ParseFailed { .. }));
    assert!(err.snippet().contains("\"mcp\""));
    assert!(err.snippet().contains(UNIX_BIN));
    assert!(matches!(
        inspect_mcp_config(McpHarness::OpenCode, Some(jsonc)),
        McpConfigState::Unparseable { .. }
    ));

    let corrupt_json = "{ not valid json";
    let err = merge_mcp_config(McpHarness::Cursor, Some(corrupt_json), UNIX_BIN)
        .expect_err("corrupt JSON must be refused");
    assert!(matches!(err, ConfigMergeError::ParseFailed { .. }));
    assert!(err.snippet().contains("\"mcpServers\""));

    let wrong_shape = r#"{"mcpServers": ["not-an-object"]}"#;
    let err = merge_mcp_config(McpHarness::ClaudeCode, Some(wrong_shape), UNIX_BIN)
        .expect_err("non-object mcpServers must be refused");
    assert!(matches!(err, ConfigMergeError::UnexpectedShape { .. }));

    let corrupt_toml = "[mcp_servers\nbroken = ";
    let err = merge_mcp_config(McpHarness::Codex, Some(corrupt_toml), UNIX_BIN)
        .expect_err("corrupt TOML must be refused");
    assert!(matches!(err, ConfigMergeError::ParseFailed { .. }));
    assert!(err.snippet().contains("[mcp_servers.macrod]"));
}

#[test]
fn managed_marker_protects_hand_edited_macro_rc_files_unless_forced() {
    let md = render_macro_rc(CommandFormat::Markdown);
    // YAML frontmatter MUST start at line 1 byte 0 so agent skill parsers accept it.
    assert!(md.starts_with("---\n"));
    assert!(md.contains(&format!("---\n{MARKDOWN_MANAGED_MARKER}\n")));
    assert!(has_managed_marker(md, CommandFormat::Markdown));

    let toml_cmd = render_macro_rc(CommandFormat::Toml);
    assert!(toml_cmd.starts_with(TOML_MANAGED_MARKER));
    assert!(has_managed_marker(toml_cmd, CommandFormat::Toml));
    // Gemini CLI macro-rc.toml must parse as valid TOML with description and prompt.
    let parsed: DocumentMut = toml_cmd.parse().expect("macro-rc.toml must be valid TOML");
    assert!(parsed.get("description").and_then(Item::as_str).is_some());
    assert!(parsed.get("prompt").and_then(Item::as_str).is_some());

    // Hand-edited Markdown without marker (with or without frontmatter) is refused unless forced.
    let user_md = "# My custom macro-rc\nDo something custom.\n";
    let user_frontmatter_md = "---\nname: macro-rc\n---\n# My custom prompt\n";
    for custom in [user_md, user_frontmatter_md] {
        assert!(!has_managed_marker(custom, CommandFormat::Markdown));
        assert_eq!(
            plan_command_file_write(Some(custom), CommandFormat::Markdown, false),
            CommandWritePlan::RefusedHandEdited
        );
        assert_eq!(
            plan_command_file_write(Some(custom), CommandFormat::Markdown, true),
            CommandWritePlan::Write(md)
        );
        assert_eq!(
            plan_command_file_remove(Some(custom), CommandFormat::Markdown),
            CommandRemovePlan::SkipHandEdited
        );
    }

    // Legacy line-1 managed marker AND canonical post-frontmatter marker both update & delete cleanly.
    let old_managed = "<!-- managed-by: macrod -->\nold body\n";
    assert!(has_managed_marker(old_managed, CommandFormat::Markdown));
    assert_eq!(
        plan_command_file_write(Some(old_managed), CommandFormat::Markdown, false),
        CommandWritePlan::Write(md)
    );
    assert_eq!(
        plan_command_file_write(Some(md), CommandFormat::Markdown, false),
        CommandWritePlan::Unchanged
    );
    assert_eq!(
        plan_command_file_remove(Some(md), CommandFormat::Markdown),
        CommandRemovePlan::Remove
    );
}

#[test]
fn stable_launcher_path_prefers_stable_and_never_uses_versioned_windows_core() {
    // Unix prefers ~/.local/bin/macrod when installed.
    let unix_stable = resolve_stable_launcher_path(&LauncherPathInput {
        is_windows: false,
        current_exe: Some(PathBuf::from("/nix/store/abc-macrod/bin/macrod")),
        unix_stable_candidate: Some(PathBuf::from("/home/user/.local/bin/macrod")),
        unix_stable_exists: true,
        windows_stable_candidate: None,
        windows_stable_exists: false,
    });
    assert_eq!(unix_stable, PathBuf::from("/home/user/.local/bin/macrod"));

    // Unix falls back cleanly to current_exe when ~/.local/bin/macrod is absent.
    let unix_fallback = resolve_stable_launcher_path(&LauncherPathInput {
        is_windows: false,
        current_exe: Some(PathBuf::from("/opt/bin/macrod")),
        unix_stable_candidate: Some(PathBuf::from("/home/user/.local/bin/macrod")),
        unix_stable_exists: false,
        windows_stable_candidate: None,
        windows_stable_exists: false,
    });
    assert_eq!(unix_fallback, PathBuf::from("/opt/bin/macrod"));

    // Windows versioned core path MUST rewrite to stable sibling macrod.exe.
    let win_versioned = resolve_stable_launcher_path(&LauncherPathInput {
        is_windows: true,
        current_exe: Some(PathBuf::from(
            r"C:\Users\demo\AppData\Local\Programs\macrod\versions\v2026.12.10.0\macrod-core.exe",
        )),
        unix_stable_candidate: None,
        unix_stable_exists: false,
        windows_stable_candidate: Some(PathBuf::from(
            r"C:\Users\demo\AppData\Local\Programs\macrod\macrod.exe",
        )),
        windows_stable_exists: true,
    });
    assert_eq!(
        win_versioned,
        PathBuf::from(r"C:\Users\demo\AppData\Local\Programs\macrod\macrod.exe")
    );
    assert!(!win_versioned.to_string_lossy().contains("versions"));
    assert!(!win_versioned.to_string_lossy().contains("macrod-core.exe"));

    // Custom Windows install dir with versions\<tag>\macrod-core.exe keeps that custom root's launcher.
    let win_custom = resolve_stable_launcher_path(&LauncherPathInput {
        is_windows: true,
        current_exe: Some(PathBuf::from(
            r"D:\tools\macrod\versions\v2026.12.10.0\macrod-core.exe",
        )),
        unix_stable_candidate: None,
        unix_stable_exists: false,
        windows_stable_candidate: None,
        windows_stable_exists: false,
    });
    assert_eq!(win_custom, PathBuf::from(r"D:\tools\macrod\macrod.exe"));

    // Mixed Windows separators (`\` and `/`) also rewrite cleanly to stable launcher.
    let win_mixed = windows_launcher_from_versioned_core(Path::new(
        r"C:\Users\demo/AppData/Local/Programs/macrod/versions/v2026.12.10.0/macrod-core.exe",
    ));
    assert_eq!(
        win_mixed,
        Some(PathBuf::from(
            r"C:\Users\demo\AppData\Local\Programs\macrod\macrod.exe"
        ))
    );
}

#[test]
fn harness_slug_parsing_and_detection_only_match_installed_tools() {
    assert_eq!(
        "claude".parse::<McpHarness>().unwrap(),
        McpHarness::ClaudeCode
    );
    assert_eq!(
        "claude-code".parse::<McpHarness>().unwrap(),
        McpHarness::ClaudeCode
    );
    assert_eq!("codex".parse::<McpHarness>().unwrap(), McpHarness::Codex);
    assert_eq!("cursor".parse::<McpHarness>().unwrap(), McpHarness::Cursor);
    assert_eq!(
        "windsurf".parse::<McpHarness>().unwrap(),
        McpHarness::Windsurf
    );
    assert_eq!(
        "opencode".parse::<McpHarness>().unwrap(),
        McpHarness::OpenCode
    );
    assert_eq!(
        "antigravity".parse::<McpHarness>().unwrap(),
        McpHarness::Antigravity
    );
    assert_eq!(
        "agy".parse::<McpHarness>().unwrap(),
        McpHarness::Antigravity
    );
    assert_eq!(
        "gemini".parse::<McpHarness>().unwrap(),
        McpHarness::GeminiCli
    );
    assert!("not-a-harness".parse::<McpHarness>().is_err());

    let empty = DetectionFacts::default();
    for &harness in McpHarness::ALL {
        assert!(!is_harness_detected(harness, &empty));
    }

    let only_codex = DetectionFacts {
        codex_dir_exists: true,
        ..DetectionFacts::default()
    };
    assert!(is_harness_detected(McpHarness::Codex, &only_codex));
    assert!(!is_harness_detected(McpHarness::Cursor, &only_codex));
    assert!(!is_harness_detected(McpHarness::Windsurf, &only_codex));
}

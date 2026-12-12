use clap::{CommandFactory as _, Parser as _};

use super::*;
use crate::{Args, Command};

#[test]
fn cli_subcommands_validate_and_parse_setup_mcp_and_service_unit_flags() {
    // Clap debug_assert verifies there are no conflicting short/long flags or
    // malformed subcommand definitions across the entire `macrod` binary.
    Args::command().debug_assert();

    let parsed = Args::try_parse_from([
        "macrod",
        "setup-mcp",
        "--only",
        "claude,codex",
        "--quiet",
        "--force",
    ])
    .expect("setup-mcp parses");
    let Some(Command::SetupMcp {
        status,
        uninstall,
        only,
        quiet,
        force,
    }) = parsed.command
    else {
        panic!("expected SetupMcp");
    };
    assert!(!status);
    assert!(!uninstall);
    assert!(quiet);
    assert!(force);
    assert_eq!(
        only.unwrap(),
        vec![
            macrod_core::setup_mcp::McpHarness::ClaudeCode,
            macrod_core::setup_mcp::McpHarness::Codex,
        ]
    );

    // --status and --uninstall conflict cleanly.
    assert!(Args::try_parse_from(["macrod", "setup-mcp", "--status", "--uninstall"]).is_err());

    let su = Args::try_parse_from(["macrod", "service-unit", "install", "--profile", "work"])
        .expect("service-unit install parses");
    let Some(Command::ServiceUnit { action, profile }) = su.command else {
        panic!("expected ServiceUnit");
    };
    assert!(profile.is_none());
    let ServiceUnitAction::Install {
        profile: action_profile,
    } = action
    else {
        panic!("expected Install");
    };
    assert_eq!(action_profile.unwrap().as_str(), "work");

    // Profile before subcommand also parses (`macrod service-unit --profile work status`).
    let su_prefix = Args::try_parse_from(["macrod", "service-unit", "--profile", "work", "status"])
        .expect("service-unit --profile before action parses");
    let Some(Command::ServiceUnit { action, profile }) = su_prefix.command else {
        panic!("expected ServiceUnit");
    };
    assert_eq!(profile.unwrap().as_str(), "work");
    assert!(matches!(
        action,
        ServiceUnitAction::Status { profile: None }
    ));

    // Injection attempt in --profile is rejected by ProfileName / clap.
    assert!(
        Args::try_parse_from(["macrod", "service-unit", "install", "--profile", "../bad"]).is_err()
    );
    assert!(
        Args::try_parse_from([
            "macrod",
            "service-unit",
            "install",
            "--profile",
            "work;whoami"
        ])
        .is_err()
    );
}

#[test]
fn build_spec_populates_profile_and_non_empty_launcher_path() {
    let profile = ServiceProfile::try_new("dev_1").unwrap();
    let spec = build_spec(
        Some(&profile),
        Some(PathBuf::from("/tmp/macrod-dev_1.log")),
        Some(r"WORKSTATION\demo".to_owned()),
    );
    assert!(!spec.macrod_bin.is_empty());
    assert_eq!(spec.profile.as_ref().unwrap().as_str(), "dev_1");
    assert_eq!(spec.log_path.as_deref(), Some("/tmp/macrod-dev_1.log"));
    assert_eq!(spec.windows_user_id.as_deref(), Some(r"WORKSTATION\demo"));
}

#[test]
fn resolve_linux_config_root_ignores_relative_xdg_config_home() {
    let home = Path::new("/home/demo");
    assert_eq!(
        resolve_linux_config_root(Some("/custom/xdg"), Some(home)),
        Some(PathBuf::from("/custom/xdg"))
    );
    assert_eq!(
        resolve_linux_config_root(Some("relative/xdg"), Some(home)),
        Some(PathBuf::from("/home/demo/.config"))
    );
    assert_eq!(
        resolve_linux_config_root(Some("   "), Some(home)),
        Some(PathBuf::from("/home/demo/.config"))
    );
    assert_eq!(
        resolve_linux_config_root(None, Some(home)),
        Some(PathBuf::from("/home/demo/.config"))
    );
}

//! Cross-platform OS background service unit manager (`macrod service-unit`):
//! - macOS: `launchd` LaunchAgent (`~/Library/LaunchAgents/com.macro.macrod[.profile].plist`)
//! - Linux: `systemd --user` (`~/.config/systemd/user/macrod[-profile].service`)
//! - Windows: Scheduled Task (`Macrod[-profile]`) via `schtasks` + Task Scheduler XML.
//!
//! All unit rendering, XML/systemd escaping, profile validation, UTF-16LE BOM
//! encoding, and argument construction live in [`macrod_core::service_unit`].

use std::path::{Path, PathBuf};

use macrod_core::service_unit::{ServiceProfile, ServiceUnitSpec};
use rootcause::prelude::ResultExt as _;

use crate::mcp_setup;
use crate::profiles::ProfileName;

#[cfg(test)]
mod test;

/// Action for `macrod service-unit <install | uninstall | status>`.
#[derive(Debug, Clone, clap::Subcommand)]
pub(crate) enum ServiceUnitAction {
    /// Install and enable the OS background service unit for `macrod`.
    Install {
        /// Named profile, `~/.macrod/profiles/<name>.toml`.
        #[arg(long)]
        profile: Option<ProfileName>,
    },
    /// Stop, disable, and remove the OS background service unit for `macrod`.
    Uninstall {
        /// Named profile, `~/.macrod/profiles/<name>.toml`.
        #[arg(long)]
        profile: Option<ProfileName>,
    },
    /// Report whether the OS background service unit is installed and active.
    Status {
        /// Named profile, `~/.macrod/profiles/<name>.toml`.
        #[arg(long)]
        profile: Option<ProfileName>,
    },
}

/// CLI entry point for `macrod service-unit`.
pub(crate) fn run(
    action: ServiceUnitAction,
    parent_profile: Option<ProfileName>,
) -> rootcause::Result<()> {
    let (kind, action_profile) = match action {
        ServiceUnitAction::Install { profile } => (ActionKind::Install, profile),
        ServiceUnitAction::Uninstall { profile } => (ActionKind::Uninstall, profile),
        ServiceUnitAction::Status { profile } => (ActionKind::Status, profile),
    };
    let merged_profile = action_profile.or(parent_profile);
    let profile = merged_profile
        .map(|name| ServiceProfile::try_new(name.as_str()))
        .transpose()
        .context("invalid profile name for service unit")?;

    let output = run_platform(kind, profile.as_ref())?;
    print!("{output}");
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionKind {
    Install,
    Uninstall,
    Status,
}

fn build_spec(
    profile: Option<&ServiceProfile>,
    log_path: Option<PathBuf>,
    windows_user_id: Option<String>,
) -> ServiceUnitSpec {
    let macrod_bin = mcp_setup::stable_launcher_path()
        .to_string_lossy()
        .into_owned();
    ServiceUnitSpec {
        macrod_bin,
        profile: profile.cloned(),
        log_path: log_path.map(|path| path.to_string_lossy().into_owned()),
        windows_user_id,
    }
}

/// Resolve the XDG config directory on Linux: per the XDG Base Directory
/// Specification, relative `XDG_CONFIG_HOME` values must be ignored in favor
/// of `$HOME/.config`.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn resolve_linux_config_root(
    xdg_config_home: Option<&str>,
    home: Option<&Path>,
) -> Option<PathBuf> {
    xdg_config_home
        .map(str::trim)
        .filter(|val| !val.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.map(|home| home.join(".config")))
}

// ---------------------------------------------------------------------------
// macOS: launchd LaunchAgent
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
fn config_is_paired_for_profile(
    macrod_home: &crate::profiles::MacrodHome,
    profile: Option<&ServiceProfile>,
) -> bool {
    let path = match profile {
        Some(profile) => match profile.as_str().parse::<ProfileName>() {
            Ok(parsed) => macrod_home.profile_config(&parsed),
            Err(_) => return false,
        },
        None => macrod_home.default_config(),
    };
    path.is_file()
        && crate::config::Config::load(&path)
            .ok()
            .and_then(|cfg| cfg.credentials)
            .is_some_and(|creds| creds.is_valid())
}

#[cfg(target_os = "macos")]
fn run_platform(kind: ActionKind, profile: Option<&ServiceProfile>) -> rootcause::Result<String> {
    use std::process::Command;

    use macrod_core::service_unit::{
        launchctl_bootout_args, launchctl_bootstrap_args, launchctl_print_args, launchd_label,
        launchd_plist_relative_path, render_launchd_plist,
    };

    use crate::mcp_server::{DEFAULT_PROFILE_NAME, auto_start_log_path, ipc::user_home_dir};
    use crate::profiles::MacrodHome;

    let home = user_home_dir().ok_or_else(|| rootcause::report!("no home directory: set HOME"))?;
    let macrod_home = MacrodHome::locate()?;
    let log_path = match profile {
        Some(profile) => auto_start_log_path(macrod_home.directory(), profile.as_str(), true),
        None => auto_start_log_path(macrod_home.directory(), DEFAULT_PROFILE_NAME, false),
    };
    let plist_path = home.join(launchd_plist_relative_path(profile));
    let label = launchd_label(profile);
    let uid = rustix::process::geteuid().as_raw();

    match kind {
        ActionKind::Install => {
            if let Some(log_dir) = log_path.parent() {
                let root = if log_dir.starts_with(&home) {
                    home.as_path()
                } else {
                    log_dir
                };
                mcp_setup::fs::ensure_dir_no_symlinks_under(root, log_dir, true)
                    .context("could not create ~/.macrod directory")?;
            }
            let spec = build_spec(profile, Some(log_path), None);
            let plist =
                render_launchd_plist(&spec).context("could not render LaunchAgent plist")?;
            mcp_setup::fs::write_preserving_permissions_under(
                &home,
                &plist_path,
                plist.as_bytes(),
                false,
            )
            .context(format!(
                "could not write LaunchAgent at {}",
                plist_path.display()
            ))?;

            // Skip `launchctl bootstrap` until the machine is paired so fresh
            // installs do not spawn an immediately exiting background daemon.
            if !config_is_paired_for_profile(&macrod_home, profile) {
                let pair_cmd = match profile {
                    Some(profile) => format!("macrod --profile {profile}"),
                    None => "macrod".to_owned(),
                };
                return Ok(format!(
                    "Wrote macOS LaunchAgent at {}, but this profile is not paired yet.\n\
                     Pair first with `{pair_cmd}`, then run `macrod service-unit install` to load it immediately.\n",
                    plist_path.display()
                ));
            }

            // Unload any prior registration so bootstrap is idempotent.
            let _ = Command::new("launchctl")
                .args(launchctl_bootout_args(uid, profile))
                .output();

            let plist_str = plist_path.to_string_lossy().into_owned();
            let output = Command::new("launchctl")
                .args(launchctl_bootstrap_args(uid, &plist_str))
                .output()
                .context("failed to execute launchctl")?;
            if output.status.success() {
                Ok(format!(
                    "Installed and loaded macOS LaunchAgent {label} at {}\n",
                    plist_path.display()
                ))
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                Ok(format!(
                    "Wrote macOS LaunchAgent at {}, but `launchctl bootstrap` did not load it ({stderr}).\n\
                     Load it from a logged-in macOS GUI session with:\n\
                     \x20 launchctl bootstrap gui/{uid} {}\n",
                    plist_path.display(),
                    plist_path.display()
                ))
            }
        }
        ActionKind::Uninstall => {
            let _ = Command::new("launchctl")
                .args(launchctl_bootout_args(uid, profile))
                .output();
            let removed = mcp_setup::fs::remove_regular_file_under(&home, &plist_path).context(
                format!("could not remove LaunchAgent at {}", plist_path.display()),
            )?;
            if removed {
                Ok(format!(
                    "Unloaded and removed macOS LaunchAgent {label} ({})\n",
                    plist_path.display()
                ))
            } else {
                Ok(format!("macOS LaunchAgent {label} is not installed.\n"))
            }
        }
        ActionKind::Status => {
            let installed = mcp_setup::fs::ensure_no_symlink_components_under(&home, &plist_path)
                .is_ok()
                && plist_path.is_file();
            let loaded = Command::new("launchctl")
                .args(launchctl_print_args(uid, profile))
                .output()
                .is_ok_and(|out| out.status.success());
            Ok(format!(
                "Service: {label}\nPath: {}\nInstalled: {}\nLoaded: {}\n",
                plist_path.display(),
                if installed { "yes" } else { "no" },
                if loaded { "yes" } else { "no" },
            ))
        }
    }
}

// ---------------------------------------------------------------------------
// Linux: systemd --user
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
mod linux_env {
    macro_env_var::maybe_env_var! {
        pub struct XdgConfigHome;
    }
}

#[cfg(target_os = "linux")]
fn run_platform(kind: ActionKind, profile: Option<&ServiceProfile>) -> rootcause::Result<String> {
    use macrod_core::service_unit::{
        render_systemd_unit, systemctl_daemon_reload_args, systemctl_disable_now_args,
        systemctl_enable_now_args, systemctl_is_active_args, systemctl_is_enabled_args,
        systemd_unit_name, systemd_unit_relative_path,
    };

    use crate::mcp_server::ipc::user_home_dir;

    let xdg_val = linux_env::XdgConfigHome::new().and_then(|var| var.value().map(str::to_owned));
    let home = user_home_dir();
    let config_root = resolve_linux_config_root(xdg_val.as_deref(), home.as_deref())
        .ok_or_else(|| rootcause::report!("no config directory: set HOME or XDG_CONFIG_HOME"))?;

    let unit_name = systemd_unit_name(profile);
    let unit_path = config_root.join(systemd_unit_relative_path(profile));

    match kind {
        ActionKind::Install => {
            let spec = build_spec(profile, None, None);
            let rendered = render_systemd_unit(&spec).context("could not render systemd unit")?;
            mcp_setup::fs::write_preserving_permissions_under(
                &config_root,
                &unit_path,
                rendered.as_bytes(),
                false,
            )
            .context(format!(
                "could not write systemd unit at {}",
                unit_path.display()
            ))?;

            match run_systemctl(&systemctl_daemon_reload_args()) {
                SystemctlOutcome::Ok(_) => {}
                SystemctlOutcome::Unavailable(reason) => {
                    return Ok(format!(
                        "Wrote systemd user unit at {}, but user systemd is not available ({reason}).\n\
                         Enable it later when a user systemd session is running:\n\
                         \x20 systemctl --user daemon-reload && systemctl --user enable --now {unit_name}\n",
                        unit_path.display()
                    ));
                }
                SystemctlOutcome::Failed(stderr) => {
                    rootcause::bail!("`systemctl --user daemon-reload` failed: {stderr}");
                }
            }

            match run_systemctl(&systemctl_enable_now_args(profile)) {
                SystemctlOutcome::Ok(_) => Ok(format!(
                    "Installed and enabled systemd user service {unit_name} at {}\n",
                    unit_path.display()
                )),
                SystemctlOutcome::Unavailable(reason) => Ok(format!(
                    "Wrote systemd user unit at {}, but user systemd is not available ({reason}).\n\
                     Enable it later when a user systemd session is running:\n\
                     \x20 systemctl --user daemon-reload && systemctl --user enable --now {unit_name}\n",
                    unit_path.display()
                )),
                SystemctlOutcome::Failed(stderr) => {
                    rootcause::bail!(
                        "`systemctl --user enable --now {unit_name}` failed: {stderr}"
                    );
                }
            }
        }
        ActionKind::Uninstall => {
            let _ = run_systemctl(&systemctl_disable_now_args(profile));
            let removed =
                mcp_setup::fs::remove_regular_file_under(&config_root, &unit_path).context(
                    format!("could not remove systemd unit at {}", unit_path.display()),
                )?;
            let _ = run_systemctl(&systemctl_daemon_reload_args());
            if removed {
                Ok(format!(
                    "Disabled and removed systemd user service {unit_name} ({})\n",
                    unit_path.display()
                ))
            } else {
                Ok(format!(
                    "systemd user service {unit_name} is not installed.\n"
                ))
            }
        }
        ActionKind::Status => {
            let installed =
                mcp_setup::fs::ensure_no_symlink_components_under(&config_root, &unit_path).is_ok()
                    && unit_path.is_file();
            let enabled = match run_systemctl(&systemctl_is_enabled_args(profile)) {
                SystemctlOutcome::Ok(stdout) => stdout,
                SystemctlOutcome::Unavailable(reason) => format!("unavailable ({reason})"),
                SystemctlOutcome::Failed(stderr) => {
                    if stderr.is_empty() {
                        "disabled".to_owned()
                    } else {
                        stderr
                    }
                }
            };
            let active = match run_systemctl(&systemctl_is_active_args(profile)) {
                SystemctlOutcome::Ok(stdout) => stdout,
                SystemctlOutcome::Unavailable(reason) => format!("unavailable ({reason})"),
                SystemctlOutcome::Failed(stderr) => {
                    if stderr.is_empty() {
                        "inactive".to_owned()
                    } else {
                        stderr
                    }
                }
            };
            Ok(format!(
                "Service: {unit_name}\nPath: {}\nInstalled: {}\nEnabled: {enabled}\nActive: {active}\n",
                unit_path.display(),
                if installed { "yes" } else { "no" },
            ))
        }
    }
}

#[cfg(target_os = "linux")]
enum SystemctlOutcome {
    Ok(String),
    Unavailable(String),
    Failed(String),
}

#[cfg(target_os = "linux")]
fn run_systemctl(args: &[String]) -> SystemctlOutcome {
    use std::process::Command;

    match Command::new("systemctl").args(args).output() {
        Ok(output) if output.status.success() => {
            SystemctlOutcome::Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            if macrod_core::service_unit::is_systemd_bus_unavailable(&stderr) {
                SystemctlOutcome::Unavailable(stderr)
            } else {
                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                if stderr.is_empty() {
                    SystemctlOutcome::Failed(stdout)
                } else {
                    SystemctlOutcome::Failed(stderr)
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            SystemctlOutcome::Unavailable("`systemctl` is not installed".to_owned())
        }
        Err(error) => SystemctlOutcome::Failed(error.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Windows: Scheduled Task
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod windows_env {
    macro_env_var::maybe_env_var! {
        pub struct Userdomain;
    }
    macro_env_var::maybe_env_var! {
        pub struct Username;
    }
}

#[cfg(windows)]
fn current_windows_user_id() -> rootcause::Result<String> {
    let domain = windows_env::Userdomain::new().and_then(|var| var.value().map(str::to_owned));
    let username = windows_env::Username::new().and_then(|var| var.value().map(str::to_owned));
    macrod_core::service_unit::format_windows_user_id(domain.as_deref(), username.as_deref())
        .ok_or_else(|| {
            rootcause::report!("could not determine Windows user identity (USERNAME is not set)")
        })
}

#[cfg(windows)]
fn run_platform(kind: ActionKind, profile: Option<&ServiceProfile>) -> rootcause::Result<String> {
    use std::io::Write as _;
    use std::process::Command;

    use macrod_core::service_unit::{
        encode_utf16le_bom, render_windows_task_xml, schtasks_create_args, schtasks_delete_args,
        schtasks_query_args, windows_task_name,
    };

    let task_name = windows_task_name(profile);
    match kind {
        ActionKind::Install => {
            let user_id = current_windows_user_id()?;
            let spec = build_spec(profile, None, Some(user_id));
            let xml = render_windows_task_xml(&spec)
                .context("could not render Windows Scheduled Task XML")?;
            let xml_utf16 = encode_utf16le_bom(&xml);
            let mut temp_xml = tempfile::Builder::new()
                .prefix("macrod-task-")
                .suffix(".xml")
                .tempfile()
                .context("could not create temporary task XML file")?;
            temp_xml
                .write_all(&xml_utf16)
                .context("could not write temporary task XML")?;
            temp_xml.flush()?;
            // Close the write handle before `schtasks.exe` reads the file while
            // still deleting the temporary XML file automatically on drop.
            let temp_path = temp_xml.into_temp_path();

            let xml_path = temp_path.to_string_lossy().into_owned();
            let args = schtasks_create_args(profile, &xml_path)
                .context("could not build schtasks create arguments")?;
            let output = Command::new("schtasks")
                .args(&args)
                .output()
                .context("failed to execute schtasks")?;
            if output.status.success() {
                Ok(format!(
                    "Installed Windows Scheduled Task `{task_name}` (starts at logon).\n"
                ))
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                let detail = if stderr.is_empty() { stdout } else { stderr };
                rootcause::bail!("`schtasks /Create` failed for `{task_name}`: {detail}");
            }
        }
        ActionKind::Uninstall => {
            let output = Command::new("schtasks")
                .args(schtasks_delete_args(profile))
                .output()
                .context("failed to execute schtasks")?;
            if output.status.success() {
                Ok(format!("Removed Windows Scheduled Task `{task_name}`.\n"))
            } else {
                let combined = format!(
                    "{} {}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                )
                .to_ascii_lowercase();
                if combined.contains("cannot find") || combined.contains("does not exist") {
                    Ok(format!(
                        "Windows Scheduled Task `{task_name}` is not installed.\n"
                    ))
                } else {
                    rootcause::bail!(
                        "`schtasks /Delete` failed for `{task_name}`: {}",
                        combined.trim()
                    );
                }
            }
        }
        ActionKind::Status => {
            let output = Command::new("schtasks")
                .args(schtasks_query_args(profile))
                .output()
                .context("failed to execute schtasks")?;
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                Ok(format!(
                    "Service: {task_name}\nInstalled: yes\n{}",
                    stdout.trim_start()
                ))
            } else {
                Ok(format!("Service: {task_name}\nInstalled: no\n"))
            }
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn run_platform(_kind: ActionKind, _profile: Option<&ServiceProfile>) -> rootcause::Result<String> {
    rootcause::bail!(
        "background service unit management is only supported on macOS, Linux, and Windows"
    );
}

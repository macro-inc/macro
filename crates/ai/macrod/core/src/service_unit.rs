//! Pure, zero-I/O cross-platform OS background service unit renderers and
//! argument builders (`macrod service-unit`):
//! - macOS: `launchd` LaunchAgent (`~/Library/LaunchAgents/com.macro.macrod[.profile].plist`)
//! - Linux: `systemd --user` (`~/.config/systemd/user/macrod[-profile].service`)
//! - Windows: Scheduled Task XML (`Macrod[-profile]`, `AtLogOn`, hidden, restart on failure,
//!   no battery restriction) + typed `schtasks` argument builders.
//!
//! All profile names and paths are strictly validated against control-character,
//! path-traversal, XML, systemd-specifier, and shell-injection attacks.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

#[cfg(test)]
mod test;

/// Maximum profile name length allowed in OS service labels and task names.
pub const MAX_PROFILE_NAME_LEN: usize = 64;

/// Strictly validated profile identifier safe for file paths, plist labels,
/// systemd unit names, XML, and Windows Scheduled Task names.
///
/// Accepts `[a-z0-9_][a-z0-9_-]{0,63}` (no leading `-`, no whitespace, no
/// path separators, no XML/shell/systemd metacharacters).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ServiceProfile(String);

impl ServiceProfile {
    /// Validate a profile name for use in OS service units.
    pub fn try_new(raw: impl AsRef<str>) -> Result<Self, ServiceUnitError> {
        let value = raw.as_ref();
        if value.is_empty() || value.len() > MAX_PROFILE_NAME_LEN {
            return Err(ServiceUnitError::InvalidProfile(value.to_owned()));
        }
        let mut bytes = value.bytes();
        let first = bytes.next().expect("checked non-empty");
        if !(first.is_ascii_lowercase() || first.is_ascii_digit() || first == b'_') {
            return Err(ServiceUnitError::InvalidProfile(value.to_owned()));
        }
        if !bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-') {
            return Err(ServiceUnitError::InvalidProfile(value.to_owned()));
        }
        Ok(Self(value.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ServiceProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ServiceProfile {
    type Err = ServiceUnitError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_new(s)
    }
}

/// Validation errors when constructing or rendering an OS service unit.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ServiceUnitError {
    #[error("invalid service profile `{0}`: must be 1..=64 chars matching `[a-z0-9_][a-z0-9_-]*`")]
    InvalidProfile(String),
    #[error("{field} must be non-empty and contain no ASCII control characters")]
    InvalidPathValue { field: &'static str },
    #[error("macOS LaunchAgent requires a log_path")]
    MissingLogPath,
    #[error("Windows Scheduled Task requires windows_user_id for per-user LogonTrigger")]
    MissingWindowsUserId,
}

/// Inputs required to render an OS background service unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceUnitSpec {
    /// Absolute stable launcher binary path (e.g. `~/.local/bin/macrod` or
    /// `%LOCALAPPDATA%\Programs\macrod\macrod.exe`).
    pub macrod_bin: String,
    /// Optional named profile (`None` for the default `~/.macrod/macrod.toml`).
    pub profile: Option<ServiceProfile>,
    /// Log file path for macOS LaunchAgent stdout/stderr (`~/.macrod/macrod.log`).
    pub log_path: Option<String>,
    /// Windows user identity (`DOMAIN\User` or `User`) required for a per-user
    /// non-admin `<LogonTrigger>` and `<Principal>` in Windows Task Scheduler XML.
    pub windows_user_id: Option<String>,
}

impl ServiceUnitSpec {
    fn validate_common(&self) -> Result<(), ServiceUnitError> {
        validate_path_value("macrod_bin", &self.macrod_bin)?;
        if let Some(log_path) = &self.log_path {
            validate_path_value("log_path", log_path)?;
        }
        if let Some(user_id) = &self.windows_user_id {
            validate_path_value("windows_user_id", user_id)?;
        }
        Ok(())
    }
}

fn validate_path_value(field: &'static str, value: &str) -> Result<(), ServiceUnitError> {
    if value.trim().is_empty() || value.chars().any(char::is_control) {
        return Err(ServiceUnitError::InvalidPathValue { field });
    }
    Ok(())
}

/// Arguments passed to `macrod` by every OS background service unit.
#[must_use]
pub fn service_args(profile: Option<&ServiceProfile>) -> Vec<String> {
    let mut args = vec!["service".to_owned(), "--ignore-stdin-eof".to_owned()];
    if let Some(profile) = profile {
        args.push("--profile".to_owned());
        args.push(profile.as_str().to_owned());
    }
    args
}

/// Escape text safely for XML element bodies and attributes.
#[must_use]
pub fn xml_escape(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

// ---------------------------------------------------------------------------
// macOS: launchd LaunchAgent
// ---------------------------------------------------------------------------

/// `launchd` LaunchAgent label (`com.macro.macrod` or `com.macro.macrod.<profile>`).
#[must_use]
pub fn launchd_label(profile: Option<&ServiceProfile>) -> String {
    match profile {
        Some(profile) => format!("com.macro.macrod.{profile}"),
        None => "com.macro.macrod".to_owned(),
    }
}

/// Relative path under `$HOME` for the macOS LaunchAgent plist.
#[must_use]
pub fn launchd_plist_relative_path(profile: Option<&ServiceProfile>) -> PathBuf {
    PathBuf::from("Library")
        .join("LaunchAgents")
        .join(format!("{}.plist", launchd_label(profile)))
}

/// Render a macOS `launchd` LaunchAgent property list XML document.
pub fn render_launchd_plist(spec: &ServiceUnitSpec) -> Result<String, ServiceUnitError> {
    spec.validate_common()?;
    let log_path = spec
        .log_path
        .as_deref()
        .ok_or(ServiceUnitError::MissingLogPath)?;

    let label = launchd_label(spec.profile.as_ref());
    let mut program_args = Vec::new();
    program_args.push(spec.macrod_bin.clone());
    program_args.extend(service_args(spec.profile.as_ref()));

    let mut args_xml = String::new();
    for arg in &program_args {
        args_xml.push_str("        <string>");
        args_xml.push_str(&xml_escape(arg));
        args_xml.push_str("</string>\n");
    }

    let escaped_label = xml_escape(&label);
    let escaped_log = xml_escape(log_path);

    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \x20   <key>Label</key>\n\
         \x20   <string>{escaped_label}</string>\n\
         \x20   <key>ProgramArguments</key>\n\
         \x20   <array>\n\
         {args_xml}\
         \x20   </array>\n\
         \x20   <key>RunAtLoad</key>\n\
         \x20   <true/>\n\
         \x20   <key>KeepAlive</key>\n\
         \x20   <dict>\n\
         \x20       <key>SuccessfulExit</key>\n\
         \x20       <false/>\n\
         \x20   </dict>\n\
         \x20   <key>StandardOutPath</key>\n\
         \x20   <string>{escaped_log}</string>\n\
         \x20   <key>StandardErrorPath</key>\n\
         \x20   <string>{escaped_log}</string>\n\
         </dict>\n\
         </plist>\n"
    ))
}

/// Typed `launchctl bootstrap` arguments (zero shell interpolation).
#[must_use]
pub fn launchctl_bootstrap_args(uid: u32, plist_path: &str) -> Vec<String> {
    vec![
        "bootstrap".to_owned(),
        format!("gui/{uid}"),
        plist_path.to_owned(),
    ]
}

/// Typed `launchctl bootout` arguments for unloading an existing LaunchAgent.
#[must_use]
pub fn launchctl_bootout_args(uid: u32, profile: Option<&ServiceProfile>) -> Vec<String> {
    vec![
        "bootout".to_owned(),
        format!("gui/{uid}/{}", launchd_label(profile)),
    ]
}

/// Typed `launchctl print` arguments for inspecting LaunchAgent status.
#[must_use]
pub fn launchctl_print_args(uid: u32, profile: Option<&ServiceProfile>) -> Vec<String> {
    vec![
        "print".to_owned(),
        format!("gui/{uid}/{}", launchd_label(profile)),
    ]
}

// ---------------------------------------------------------------------------
// Linux: systemd --user
// ---------------------------------------------------------------------------

/// `systemd --user` unit name (`macrod.service` or `macrod-<profile>.service`).
#[must_use]
pub fn systemd_unit_name(profile: Option<&ServiceProfile>) -> String {
    match profile {
        Some(profile) => format!("macrod-{profile}.service"),
        None => "macrod.service".to_owned(),
    }
}

/// Relative path under `$XDG_CONFIG_HOME` (default `~/.config`) for the unit file.
#[must_use]
pub fn systemd_unit_relative_path(profile: Option<&ServiceProfile>) -> PathBuf {
    PathBuf::from("systemd")
        .join("user")
        .join(systemd_unit_name(profile))
}

/// Escape an executable path or argument for `ExecStart=` per `systemd.syntax(7)`:
/// escapes `%` (specifier prefix), `\`, `"`, and `$` (env expansion), wrapping
/// in double quotes so whitespace and special characters are preserved verbatim.
#[must_use]
pub fn systemd_escape_exec_arg(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '%' => out.push_str("%%"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("$$"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Render a Linux `systemd --user` service unit file.
pub fn render_systemd_unit(spec: &ServiceUnitSpec) -> Result<String, ServiceUnitError> {
    spec.validate_common()?;

    let description = match &spec.profile {
        Some(profile) => format!("Macro agent daemon (macrod, profile {profile})"),
        None => "Macro agent daemon (macrod)".to_owned(),
    };
    let condition_config = match &spec.profile {
        Some(profile) => format!("%h/.macrod/profiles/{profile}.toml"),
        None => "%h/.macrod/macrod.toml".to_owned(),
    };

    let mut exec_parts = Vec::new();
    exec_parts.push(systemd_escape_exec_arg(&spec.macrod_bin));
    for arg in service_args(spec.profile.as_ref()) {
        // Known ASCII CLI tokens need no quotes, keeping the unit clean while
        // still quoting any unexpected value safely.
        if arg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            exec_parts.push(arg);
        } else {
            exec_parts.push(systemd_escape_exec_arg(&arg));
        }
    }
    let exec_start = exec_parts.join(" ");

    Ok(format!(
        "[Unit]\n\
         Description={description}\n\
         After=network-online.target\n\
         Wants=network-online.target\n\
         ConditionPathExists={condition_config}\n\
         \n\
         [Service]\n\
         Type=simple\n\
         ExecStart={exec_start}\n\
         Restart=on-failure\n\
         RestartSec=5\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    ))
}

/// Typed `systemctl --user daemon-reload` arguments.
#[must_use]
pub fn systemctl_daemon_reload_args() -> Vec<String> {
    vec!["--user".to_owned(), "daemon-reload".to_owned()]
}

/// Typed `systemctl --user enable --now <unit>` arguments.
#[must_use]
pub fn systemctl_enable_now_args(profile: Option<&ServiceProfile>) -> Vec<String> {
    vec![
        "--user".to_owned(),
        "enable".to_owned(),
        "--now".to_owned(),
        systemd_unit_name(profile),
    ]
}

/// Typed `systemctl --user disable --now <unit>` arguments.
#[must_use]
pub fn systemctl_disable_now_args(profile: Option<&ServiceProfile>) -> Vec<String> {
    vec![
        "--user".to_owned(),
        "disable".to_owned(),
        "--now".to_owned(),
        systemd_unit_name(profile),
    ]
}

/// Typed `systemctl --user is-enabled <unit>` arguments.
#[must_use]
pub fn systemctl_is_enabled_args(profile: Option<&ServiceProfile>) -> Vec<String> {
    vec![
        "--user".to_owned(),
        "is-enabled".to_owned(),
        systemd_unit_name(profile),
    ]
}

/// Typed `systemctl --user is-active <unit>` arguments.
#[must_use]
pub fn systemctl_is_active_args(profile: Option<&ServiceProfile>) -> Vec<String> {
    vec![
        "--user".to_owned(),
        "is-active".to_owned(),
        systemd_unit_name(profile),
    ]
}

/// Classify `systemctl --user` stderr indicating no user systemd session bus is
/// running (e.g. Docker container, minimal WSL, headless SSH without lingering).
#[must_use]
pub fn is_systemd_bus_unavailable(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("failed to connect to bus")
        || lower.contains("failed to connect to user scope bus")
        || lower.contains("system has not been booted with systemd")
        || lower.contains("no medium found")
        || lower.contains("transport endpoint is not connected")
}

// ---------------------------------------------------------------------------
// Windows: Scheduled Task (AtLogOn, hidden, restart on failure, battery OK)
// ---------------------------------------------------------------------------

/// Windows Scheduled Task name (`Macrod` or `Macrod-<profile>`).
#[must_use]
pub fn windows_task_name(profile: Option<&ServiceProfile>) -> String {
    match profile {
        Some(profile) => format!("Macrod-{profile}"),
        None => "Macrod".to_owned(),
    }
}

/// Format the current Windows user identity (`DOMAIN\User` or `User`) for
/// `<LogonTrigger><UserId>` and `<Principal><UserId>`.
#[must_use]
pub fn format_windows_user_id(domain: Option<&str>, username: Option<&str>) -> Option<String> {
    let user = username.map(str::trim).filter(|val| !val.is_empty())?;
    match domain.map(str::trim).filter(|val| !val.is_empty()) {
        Some(domain) => Some(format!("{domain}\\{user}")),
        None => Some(user.to_owned()),
    }
}

/// Encode a Windows Task Scheduler XML string as UTF-16LE with a leading BOM
/// (`0xFF, 0xFE`), which `schtasks.exe /Create /XML` expects when the XML
/// declaration specifies `encoding="UTF-16"`.
#[must_use]
pub fn encode_utf16le_bom(xml: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(2 + xml.len() * 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    for unit in xml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

/// Render a Windows Task Scheduler 1.2 XML definition for a per-user `AtLogOn`
/// background task with restart-on-failure and no battery restriction.
///
/// Uses `encoding="UTF-16"` so callers encode the output with
/// [`encode_utf16le_bom`] before handing it to `schtasks /Create /XML`.
pub fn render_windows_task_xml(spec: &ServiceUnitSpec) -> Result<String, ServiceUnitError> {
    spec.validate_common()?;
    let user_id = spec
        .windows_user_id
        .as_deref()
        .ok_or(ServiceUnitError::MissingWindowsUserId)?;

    let description = match &spec.profile {
        Some(profile) => format!("Macro agent daemon (macrod, profile {profile})"),
        None => "Macro agent daemon (macrod)".to_owned(),
    };
    let args = service_args(spec.profile.as_ref()).join(" ");
    let escaped_description = xml_escape(&description);
    let escaped_user_id = xml_escape(user_id);
    let escaped_command = xml_escape(&spec.macrod_bin);
    let escaped_args = xml_escape(&args);

    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n\
         <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
         \x20 <RegistrationInfo>\n\
         \x20   <Description>{escaped_description}</Description>\n\
         \x20 </RegistrationInfo>\n\
         \x20 <Triggers>\n\
         \x20   <LogonTrigger>\n\
         \x20     <Enabled>true</Enabled>\n\
         \x20     <UserId>{escaped_user_id}</UserId>\n\
         \x20   </LogonTrigger>\n\
         \x20 </Triggers>\n\
         \x20 <Principals>\n\
         \x20   <Principal id=\"Author\">\n\
         \x20     <UserId>{escaped_user_id}</UserId>\n\
         \x20     <LogonType>InteractiveToken</LogonType>\n\
         \x20     <RunLevel>LeastPrivilege</RunLevel>\n\
         \x20   </Principal>\n\
         \x20 </Principals>\n\
         \x20 <Settings>\n\
         \x20   <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n\
         \x20   <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\n\
         \x20   <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\n\
         \x20   <AllowHardTerminate>true</AllowHardTerminate>\n\
         \x20   <StartWhenAvailable>true</StartWhenAvailable>\n\
         \x20   <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\n\
         \x20   <AllowStartOnDemand>true</AllowStartOnDemand>\n\
         \x20   <Enabled>true</Enabled>\n\
         \x20   <Hidden>true</Hidden>\n\
         \x20   <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\n\
         \x20   <RestartOnFailure>\n\
         \x20     <Interval>PT1M</Interval>\n\
         \x20     <Count>3</Count>\n\
         \x20   </RestartOnFailure>\n\
         \x20 </Settings>\n\
         \x20 <Actions Context=\"Author\">\n\
         \x20   <Exec>\n\
         \x20     <Command>{escaped_command}</Command>\n\
         \x20     <Arguments>{escaped_args}</Arguments>\n\
         \x20   </Exec>\n\
         \x20 </Actions>\n\
         </Task>\n"
    ))
}

/// Typed `schtasks /Create /F /TN <name> /XML <xml_path>` arguments.
pub fn schtasks_create_args(
    profile: Option<&ServiceProfile>,
    xml_path: &str,
) -> Result<Vec<String>, ServiceUnitError> {
    validate_path_value("xml_path", xml_path)?;
    Ok(vec![
        "/Create".to_owned(),
        "/F".to_owned(),
        "/TN".to_owned(),
        windows_task_name(profile),
        "/XML".to_owned(),
        xml_path.to_owned(),
    ])
}

/// Typed `schtasks /Delete /F /TN <name>` arguments.
#[must_use]
pub fn schtasks_delete_args(profile: Option<&ServiceProfile>) -> Vec<String> {
    vec![
        "/Delete".to_owned(),
        "/F".to_owned(),
        "/TN".to_owned(),
        windows_task_name(profile),
    ]
}

/// Typed `schtasks /Query /TN <name> /FO LIST` arguments.
#[must_use]
pub fn schtasks_query_args(profile: Option<&ServiceProfile>) -> Vec<String> {
    vec![
        "/Query".to_owned(),
        "/TN".to_owned(),
        windows_task_name(profile),
        "/FO".to_owned(),
        "LIST".to_owned(),
    ]
}

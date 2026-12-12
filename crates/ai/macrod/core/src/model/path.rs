//! Validated socket and working-directory path newtypes.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::ids::DomainError;

/// Maximum Unix `sockaddr_un.sun_path` length (104 bytes on macOS including
/// the trailing NUL byte, leaving 103 usable bytes).
pub const MAX_UNIX_SUN_PATH_BYTES: usize = 103;

const WINDOWS_NAMED_PIPE_PREFIX: &str = r"\\.\pipe\";

/// Validated absolute socket or Windows named-pipe path.
///
/// On Unix, enforces absolute path, no NUL bytes, and byte length `<= 103`
/// (`sun_path` bound on macOS). On Windows, accepts either an absolute path or
/// a `\\.\pipe\<name>` named pipe path.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "PathBuf", into = "PathBuf")]
pub struct SocketPath(PathBuf);

impl SocketPath {
    /// Validate `path` using the current platform's socket path rules.
    pub fn try_new(path: impl Into<PathBuf>) -> Result<Self, DomainError> {
        let path = path.into();
        #[cfg(unix)]
        {
            Self::try_new_unix(path)
        }
        #[cfg(not(unix))]
        {
            let raw = path.to_string_lossy();
            if raw.starts_with(WINDOWS_NAMED_PIPE_PREFIX) {
                Self::try_new_windows_pipe(raw.as_ref())
            } else if path.as_os_str().is_empty() || !path.is_absolute() {
                Err(DomainError::InvalidSocketPath(
                    "socket path must be absolute or a \\\\.\\pipe\\... named pipe",
                ))
            } else if raw.contains('\0') {
                Err(DomainError::InvalidSocketPath(
                    "socket path must not contain NUL bytes",
                ))
            } else if has_parent_dir(&path) {
                Err(DomainError::InvalidSocketPath(
                    "socket path must not contain parent directory (`..`) segments",
                ))
            } else {
                Ok(Self(path))
            }
        }
    }

    /// Validate a Unix domain socket path explicitly (usable in cross-platform
    /// tests regardless of host OS).
    pub fn try_new_unix(path: impl Into<PathBuf>) -> Result<Self, DomainError> {
        let path = path.into();
        let raw = path
            .to_str()
            .ok_or(DomainError::InvalidSocketPath("socket path must be UTF-8"))?;
        if raw.is_empty() {
            return Err(DomainError::InvalidSocketPath(
                "socket path must not be empty",
            ));
        }
        if raw.contains('\0') {
            return Err(DomainError::InvalidSocketPath(
                "socket path must not contain NUL bytes",
            ));
        }
        if !raw.starts_with('/') {
            return Err(DomainError::InvalidSocketPath(
                "Unix socket path must be absolute",
            ));
        }
        if has_parent_dir(&path) {
            return Err(DomainError::InvalidSocketPath(
                "Unix socket path must not contain parent directory (`..`) segments",
            ));
        }
        if raw.len() > MAX_UNIX_SUN_PATH_BYTES {
            return Err(DomainError::InvalidSocketPath(
                "Unix socket path exceeds 103-byte sun_path limit",
            ));
        }
        Ok(Self(path))
    }

    /// Validate a Windows named-pipe path (`\\.\pipe\<name>`).
    pub fn try_new_windows_pipe(raw: &str) -> Result<Self, DomainError> {
        let suffix =
            raw.strip_prefix(WINDOWS_NAMED_PIPE_PREFIX)
                .ok_or(DomainError::InvalidSocketPath(
                    "Windows pipe path must start with \\\\.\\pipe\\",
                ))?;
        if suffix.is_empty()
            || suffix == "."
            || suffix == ".."
            || suffix.contains(['\\', '/', '\0'])
        {
            return Err(DomainError::InvalidSocketPath(
                "Windows pipe name must be a single non-empty segment",
            ));
        }
        Ok(Self(PathBuf::from(raw)))
    }

    /// Deterministic local IPC socket/pipe path for a daemon profile:
    /// - Unix: `<macrod_dir>/run/<profile>.sock`
    /// - Windows: `\\.\pipe\macrod-mcp-<profile>`
    pub fn for_profile(macrod_dir: &Path, profile_name: &str) -> Result<Self, DomainError> {
        validate_profile_segment(profile_name)?;
        #[cfg(unix)]
        {
            Self::try_new_unix(macrod_dir.join("run").join(format!("{profile_name}.sock")))
        }
        #[cfg(not(unix))]
        {
            let _ = macrod_dir;
            Self::try_new_windows_pipe(&format!(
                "{WINDOWS_NAMED_PIPE_PREFIX}macrod-mcp-{profile_name}"
            ))
        }
    }

    #[must_use]
    pub fn as_path(&self) -> &Path {
        &self.0
    }

    #[must_use]
    pub fn into_path_buf(self) -> PathBuf {
        self.0
    }
}

fn has_parent_dir(path: &Path) -> bool {
    path.components()
        .any(|component| matches!(component, Component::ParentDir))
}

fn validate_profile_segment(profile: &str) -> Result<(), DomainError> {
    if profile.is_empty()
        || profile == "."
        || profile == ".."
        || profile.contains(['/', '\\', '\0'])
        || !profile
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err(DomainError::InvalidProfileName);
    }
    let mut components = Path::new(profile).components();
    if matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none() {
        Ok(())
    } else {
        Err(DomainError::InvalidProfileName)
    }
}

impl fmt::Display for SocketPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.display())
    }
}

impl TryFrom<PathBuf> for SocketPath {
    type Error = DomainError;

    fn try_from(value: PathBuf) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<SocketPath> for PathBuf {
    fn from(value: SocketPath) -> Self {
        value.0
    }
}

/// Validated non-empty, NUL-free working directory path.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "PathBuf", into = "PathBuf")]
pub struct WorkdirPath(PathBuf);

impl WorkdirPath {
    pub fn try_new(path: impl Into<PathBuf>) -> Result<Self, DomainError> {
        let path = path.into();
        if path.as_os_str().is_empty() {
            return Err(DomainError::InvalidWorkdirPath(
                "working directory path must not be empty",
            ));
        }
        if path.to_string_lossy().contains('\0') {
            return Err(DomainError::InvalidWorkdirPath(
                "working directory path must not contain NUL bytes",
            ));
        }
        Ok(Self(path))
    }

    #[must_use]
    pub fn as_path(&self) -> &Path {
        &self.0
    }

    #[must_use]
    pub fn into_path_buf(self) -> PathBuf {
        self.0
    }
}

impl fmt::Display for WorkdirPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.display())
    }
}

impl TryFrom<PathBuf> for WorkdirPath {
    type Error = DomainError;

    fn try_from(value: PathBuf) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<WorkdirPath> for PathBuf {
    fn from(value: WorkdirPath) -> Self {
        value.0
    }
}

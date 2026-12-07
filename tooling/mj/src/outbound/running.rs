//! Which mj commands are running on this machine right now, so a run can
//! say how many others it competed with.
//!
//! Each top-level run holds a file named after its pid, containing its key,
//! in a per-user runtime directory. Files of processes that no longer exist
//! are removed when counted.

use std::path::{Path, PathBuf};

use crate::core::key::Key;
use crate::core::measurement::Registry;
use crate::core::report::Others;

pub struct Registration {
    path: PathBuf,
}

impl Registration {
    pub fn register(directory: &Path, key: &Key) -> Option<Registration> {
        std::fs::create_dir_all(directory).ok()?;
        let path = directory.join(std::process::id().to_string());
        std::fs::write(&path, key.as_str()).ok()?;
        Some(Registration { path })
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub fn count_others(directory: &Path, key: &Key) -> Others {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Others::default();
    };

    let own_pid = std::process::id();
    let mut others = Others::default();
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        if pid == own_pid {
            continue;
        }
        if !is_alive(pid) {
            let _ = std::fs::remove_file(entry.path());
            continue;
        }

        others.all += 1;
        let entry_key = std::fs::read_to_string(entry.path()).unwrap_or_default();
        if entry_key == key.as_str() {
            others.same_key += 1;
        }
    }
    others
}

fn is_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 only checks that the process exists.
    let result = unsafe { libc::kill(pid, 0) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// `$XDG_RUNTIME_DIR/mj/running`, or a per-user directory in the temp dir.
pub fn directory(env: impl Fn(&str) -> Option<String>) -> PathBuf {
    match env("XDG_RUNTIME_DIR").filter(|directory| !directory.is_empty()) {
        Some(runtime) => Path::new(&runtime).join("mj").join("running"),
        None => {
            // SAFETY: getuid has no preconditions.
            let uid = unsafe { libc::getuid() };
            std::env::temp_dir()
                .join(format!("mj-{uid}"))
                .join("running")
        }
    }
}

/// The per-user directory of running mj commands.
pub struct RunningDirectory {
    directory: PathBuf,
}

impl RunningDirectory {
    pub fn new(env: impl Fn(&str) -> Option<String>) -> RunningDirectory {
        RunningDirectory {
            directory: directory(env),
        }
    }
}

impl Registry for RunningDirectory {
    type Registration = Registration;

    fn register(&self, key: &Key) -> Option<Registration> {
        Registration::register(&self.directory, key)
    }

    fn count_others(&self, key: &Key) -> Others {
        count_others(&self.directory, key)
    }
}

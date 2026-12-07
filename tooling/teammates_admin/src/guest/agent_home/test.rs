use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use teammate_guest_protocol::command::{
    ClipboardOutcome, HandBack, HomeOutcome, ScreenCommand, ScreenDrive, ScreenOutcome,
};

use super::{AgentHome, AgentHomeConfig, HomeManagerUnit, clipboard};

const DRIVE: &str = "0123456789abcdef01234567";
const NEWER_DRIVE: &str = "fedcba9876543210fedcba98";
/// 2025-12-05T00:00:00Z.
const TAKEN_AT_MS: i64 = 1_764_892_800_000;

/// The image's rebuild unit: counts runs, says whether it is `running`, and
/// on a run writes `writes` to the status (when set) and succeeds unless
/// `failing`.
#[derive(Clone, Default)]
pub(in crate::guest) struct FakeHomeManager {
    pub runs: Arc<AtomicU32>,
    pub running: Arc<AtomicBool>,
    pub failing: Arc<AtomicBool>,
    pub writes: Arc<Mutex<Option<(PathBuf, &'static str)>>>,
}

impl HomeManagerUnit for FakeHomeManager {
    fn running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    fn rebuild(&self) -> bool {
        self.runs.fetch_add(1, Ordering::SeqCst);
        if let Some((path, word)) = self.writes.lock().unwrap().as_ref() {
            std::fs::write(path, format!("{word}\n")).unwrap();
        }
        !self.failing.load(Ordering::SeqCst)
    }
}

/// The agent's home in `directory` (`agent/`, with `agent/state`), its
/// display gate in `directory/gate`, owned by whoever runs the test (root
/// can't be asked for): macro's on a computer.
pub(in crate::guest) fn agent_home(directory: &Path, unit: FakeHomeManager) -> AgentHome {
    AgentHome::new(config(directory), Box::new(unit))
}

pub(in crate::guest) fn config(directory: &Path) -> AgentHomeConfig {
    let home = directory.join("agent");
    std::fs::create_dir_all(home.join("state")).unwrap();
    std::fs::create_dir_all(directory.join("gate")).unwrap();
    let owner = std::fs::metadata(directory).unwrap();
    AgentHomeConfig {
        home,
        state: PathBuf::from("state"),
        clipboard_marks: PathBuf::from("shared/clipboard-secrets"),
        home_status: PathBuf::from(".local/state/macro-home/status"),
        display_gate: directory.join("gate"),
        home_rebuild_unit: "macro-home-rebuild.service".to_owned(),
        user: owner.uid(),
        group: owner.gid(),
    }
}

fn drive(id: &str) -> ScreenDrive {
    ScreenDrive {
        id: id.to_owned(),
        driver: Some("Driver Name".to_owned()),
        taken_at_ms: TAKEN_AT_MS,
    }
}

fn take(id: &str) -> ScreenCommand {
    ScreenCommand::Take { drive: drive(id) }
}

fn release(id: &str, note: Option<&str>) -> ScreenCommand {
    ScreenCommand::Release {
        drive: drive(id),
        hand_back: HandBack {
            returned_at_ms: TAKEN_AT_MS + 61_000,
            note: note.map(str::to_owned),
        },
    }
}

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn mode(path: impl AsRef<Path>) -> u32 {
    std::fs::symlink_metadata(path)
        .unwrap()
        .permissions()
        .mode()
        & 0o7777
}

#[test]
fn a_take_over_shuts_the_gate_and_tells_the_agent() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    let state = directory.path().join("agent/state");

    assert_eq!(home.screen(&take(DRIVE)), ScreenOutcome::Taken {});

    assert_eq!(read(directory.path().join("gate/driver")), "");
    assert_eq!(
        read(state.join("screen-drive.json")),
        format!(
            "{{\"driveId\":\"{DRIVE}\",\"driver\":{{\"name\":\"Driver Name\"}},\"takenAt\":\"2025-12-05T00:00:00Z\"}}\n"
        )
    );
    assert_eq!(
        read(state.join("screen-driver")),
        format!("human:{DRIVE}:{TAKEN_AT_MS}\n")
    );
    for path in [
        directory.path().join("gate/driver"),
        state.join("screen-drive.json"),
        state.join("screen-driver"),
    ] {
        assert_eq!(mode(&path), 0o644, "{}", path.display());
    }
    // Nothing staged is left.
    assert_eq!(std::fs::read_dir(&state).unwrap().count(), 2);
}

#[test]
fn a_hand_back_tells_the_agent_then_opens_the_gate() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    let state = directory.path().join("agent/state");
    home.screen(&take(DRIVE));

    assert_eq!(
        home.screen(&release(DRIVE, Some("all yours"))),
        ScreenOutcome::Released {}
    );

    assert!(!directory.path().join("gate/driver").exists());
    assert!(!state.join("screen-driver").exists());
    assert_eq!(
        read(state.join("screen-drive.json")),
        format!(
            "{{\"driveId\":\"{DRIVE}\",\"driver\":{{\"name\":\"Driver Name\"}},\"takenAt\":\"2025-12-05T00:00:00Z\",\"returnedAt\":\"2025-12-05T00:01:01Z\",\"note\":\"all yours\"}}\n"
        )
    );
}

#[test]
fn a_late_hand_back_never_undoes_a_newer_take_over() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    let state = directory.path().join("agent/state");
    home.screen(&take(NEWER_DRIVE));
    let record = read(state.join("screen-drive.json"));

    assert_eq!(
        home.screen(&release(DRIVE, None)),
        ScreenOutcome::Superseded {}
    );

    assert!(directory.path().join("gate/driver").exists());
    assert_eq!(read(state.join("screen-drive.json")), record);
    assert!(read(state.join("screen-driver")).starts_with(&format!("human:{NEWER_DRIVE}:")));
}

#[test]
fn a_hand_back_with_no_advisory_still_opens_the_gate() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    std::fs::write(directory.path().join("gate/driver"), "").unwrap();

    assert_eq!(
        home.screen(&release(DRIVE, None)),
        ScreenOutcome::Released {}
    );
    assert!(!directory.path().join("gate/driver").exists());
}

#[test]
fn a_take_over_fails_when_the_gate_cant_be_shut() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    std::fs::remove_dir(directory.path().join("gate")).unwrap();

    assert_eq!(home.screen(&take(DRIVE)), ScreenOutcome::Failed {});
    // The agent isn't told of a take-over its gate doesn't hold.
    assert!(!directory.path().join("agent/state/screen-driver").exists());
}

#[test]
fn a_malformed_drive_changes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    for id in ["../../etc", "0123456789ABCDEF01234567", ""] {
        assert_eq!(home.screen(&take(id)), ScreenOutcome::Failed {}, "{id:?}");
    }
    assert!(!directory.path().join("gate/driver").exists());
}

#[test]
fn the_agent_cant_redirect_a_write_through_a_symlink() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    let state = directory.path().join("agent/state");
    let elsewhere = directory.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();

    // A staged name planted as a symlink is replaced, not written through.
    std::os::unix::fs::symlink(
        elsewhere.join("planted"),
        state.join("screen-drive.json.guest-staged"),
    )
    .unwrap();
    assert_eq!(home.screen(&take(DRIVE)), ScreenOutcome::Taken {});
    assert!(!elsewhere.join("planted").exists());
    assert!(
        std::fs::symlink_metadata(state.join("screen-drive.json"))
            .unwrap()
            .is_file()
    );

    // A state directory swapped for a symlink is refused.
    std::fs::remove_dir_all(&state).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &state).unwrap();
    assert_eq!(home.screen(&take(DRIVE)), ScreenOutcome::Failed {});
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}

#[test]
fn a_symlink_anywhere_on_the_path_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    // `shared`, between the state directory and the marks, swapped for a
    // symlink to marks that would hold the clipboard: not followed.
    let elsewhere = directory.path().join("elsewhere");
    std::fs::create_dir_all(elsewhere.join("clipboard-secrets")).unwrap();
    std::fs::write(elsewhere.join("clipboard-secrets/100"), "999999999999\n").unwrap();
    std::os::unix::fs::symlink(&elsewhere, directory.path().join("agent/state/shared")).unwrap();
    assert_eq!(home.clipboard(), ClipboardOutcome::Failed {});

    // A configured path that climbs out of the home is refused too.
    let mut climbing = config(directory.path());
    climbing.state = PathBuf::from("../gate");
    assert_eq!(
        AgentHome::new(climbing, Box::new(FakeHomeManager::default())).screen(&take(DRIVE)),
        ScreenOutcome::Failed {}
    );
    assert!(!directory.path().join("gate/screen-drive.json").exists());
}

#[cfg(target_os = "linux")]
/// Refuse `openat2` with `ENOSYS` on this thread, as systemd's
/// `RestrictSUIDSGID` does for the daemon's unit (it can't inspect the
/// call's flags).
pub(in crate::guest) fn refuse_openat2_on_this_thread() {
    const OPENAT2: u32 = 437;
    let filter = [
        // The syscall's number.
        libc::sock_filter {
            code: (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16,
            jt: 0,
            jf: 0,
            k: 0,
        },
        libc::sock_filter {
            code: (libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K) as u16,
            jt: 0,
            jf: 1,
            k: OPENAT2,
        },
        libc::sock_filter {
            code: (libc::BPF_RET | libc::BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ERRNO | libc::ENOSYS as u32,
        },
        libc::sock_filter {
            code: (libc::BPF_RET | libc::BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ALLOW,
        },
    ];
    let program = libc::sock_fprog {
        len: filter.len() as u16,
        filter: filter.as_ptr().cast_mut(),
    };
    // SAFETY: plain prctl calls; the filter outlives the call, which copies it.
    unsafe {
        assert_eq!(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0), 0);
        assert_eq!(
            libc::prctl(
                libc::PR_SET_SECCOMP,
                libc::SECCOMP_MODE_FILTER,
                &program as *const libc::sock_fprog
            ),
            0
        );
    }
}

#[test]
#[cfg(target_os = "linux")]
fn every_command_works_where_the_unit_refuses_openat2() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().to_owned();
    std::thread::spawn(move || {
        refuse_openat2_on_this_thread();
        let unit = FakeHomeManager::default();
        let home = agent_home(&path, unit.clone());
        assert_eq!(home.screen(&take(DRIVE)), ScreenOutcome::Taken {});
        assert_eq!(
            home.screen(&release(DRIVE, None)),
            ScreenOutcome::Released {}
        );
        marks(&path);
        assert_eq!(home.clipboard(), ClipboardOutcome::Clear {});
        let status = write_status(&path, "switch-failed");
        *unit.writes.lock().unwrap() = Some((status, "active"));
        assert_eq!(home.rebuild(), HomeOutcome::Rebuilt {});
    })
    .join()
    .unwrap();
}

/// `state/harness-id` holds the id and a newline, as the captcha's screen
/// link reads it, and is written again only when the id changes.
#[test]
fn the_harness_id_is_written_for_the_agent_once_per_change() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    let file = directory.path().join("agent/state/harness-id");
    let identify = |harness_id: u128| ScreenCommand::Identify {
        harness_id: uuid::Uuid::from_u128(harness_id),
    };

    assert_eq!(
        home.screen(&identify(0x0197_0000_0000_7000_8000_0000_0000_0a01)),
        ScreenOutcome::Identified {}
    );
    assert_eq!(read(&file), "01970000-0000-7000-8000-000000000a01\n");
    assert_eq!(mode(&file), 0o644);
    let written = std::fs::metadata(&file).unwrap().ino();

    // The same id on the next connect leaves the file alone.
    assert_eq!(
        home.screen(&identify(0x0197_0000_0000_7000_8000_0000_0000_0a01)),
        ScreenOutcome::Identified {}
    );
    assert_eq!(std::fs::metadata(&file).unwrap().ino(), written);

    assert_eq!(
        home.screen(&identify(0x0197_0000_0000_7000_8000_0000_0000_0a02)),
        ScreenOutcome::Identified {}
    );
    assert_eq!(read(&file), "01970000-0000-7000-8000-000000000a02\n");
    // Nothing staged is left.
    assert_eq!(
        std::fs::read_dir(directory.path().join("agent/state"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn the_agent_cant_redirect_the_harness_id_through_a_symlink() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    let state = directory.path().join("agent/state");
    let elsewhere = directory.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("target"), "untouched\n").unwrap();
    let identify = ScreenCommand::Identify {
        harness_id: uuid::Uuid::from_u128(0x0197_0000_0000_7000_8000_0000_0000_0a01),
    };

    // The file planted as a symlink is replaced, not written through.
    std::os::unix::fs::symlink(elsewhere.join("target"), state.join("harness-id")).unwrap();
    assert_eq!(home.screen(&identify), ScreenOutcome::Identified {});
    assert_eq!(read(elsewhere.join("target")), "untouched\n");
    assert!(
        std::fs::symlink_metadata(state.join("harness-id"))
            .unwrap()
            .is_file()
    );
    assert_eq!(
        read(state.join("harness-id")),
        "01970000-0000-7000-8000-000000000a01\n"
    );

    // A state directory swapped for a symlink is refused.
    std::fs::remove_dir_all(&state).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &state).unwrap();
    assert_eq!(home.screen(&identify), ScreenOutcome::Failed {});
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 1);
}

fn marks(directory: &Path) -> PathBuf {
    let marks = directory.join("agent/state/shared/clipboard-secrets");
    std::fs::create_dir_all(&marks).unwrap();
    marks
}

#[test]
fn the_clipboard_is_clear_without_marks_or_with_expired_ones() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    assert_eq!(home.clipboard(), ClipboardOutcome::Clear {});

    let marks = marks(directory.path());
    assert_eq!(home.clipboard(), ClipboardOutcome::Clear {});
    std::fs::write(marks.join("100"), "1000000000\n").unwrap();
    assert_eq!(home.clipboard(), ClipboardOutcome::Clear {});
}

#[test]
fn a_mark_still_to_come_holds_the_clipboard() {
    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    let marks = marks(directory.path());
    std::fs::write(marks.join("100"), "1000000000\n").unwrap();
    std::fs::write(marks.join("101"), "999999999999\n").unwrap();
    assert_eq!(home.clipboard(), ClipboardOutcome::Secret {});
}

#[test]
fn a_mark_that_is_not_a_time_holds_and_a_symlink_is_no_mark() {
    for (mark, holds) in [
        (&b"1000000000"[..], false),
        (b" 1000000000 \n", false),
        (b"2000000000", true),
        (b"", true),
        (b"soon", true),
        (b"-1", true),
        (b"1234567890123", true),
    ] {
        assert_eq!(
            clipboard::holds(mark, 1_500_000_000),
            holds,
            "{:?}",
            String::from_utf8_lossy(mark)
        );
    }

    let directory = tempfile::tempdir().unwrap();
    let home = agent_home(directory.path(), FakeHomeManager::default());
    let marks = marks(directory.path());
    let outside = directory.path().join("outside");
    std::fs::write(&outside, "999999999999").unwrap();
    std::os::unix::fs::symlink(&outside, marks.join("link")).unwrap();
    assert_eq!(home.clipboard(), ClipboardOutcome::Clear {});

    // A marks directory reached through a symlink can't be read: as a secret.
    std::fs::remove_dir_all(&marks).unwrap();
    std::os::unix::fs::symlink(directory.path(), &marks).unwrap();
    assert_eq!(home.clipboard(), ClipboardOutcome::Failed {});
}

#[test]
fn without_a_clock_the_clipboard_holds_a_secret() {
    let directory = tempfile::tempdir().unwrap();
    let config = config(directory.path());
    assert_eq!(clipboard::check(&config, None), ClipboardOutcome::Secret {});
}

pub(in crate::guest) fn write_status(directory: &Path, word: &str) -> PathBuf {
    let status = directory.join("agent/.local/state/macro-home/status");
    std::fs::create_dir_all(status.parent().unwrap()).unwrap();
    std::fs::write(&status, format!("{word}\n")).unwrap();
    status
}

#[test]
fn a_rebuild_runs_the_images_rebuild_only_when_the_generation_is_not_active() {
    let directory = tempfile::tempdir().unwrap();
    let unit = FakeHomeManager::default();
    let home = agent_home(directory.path(), unit.clone());

    // No status yet, or no generation: nothing to switch to.
    assert_eq!(home.rebuild(), HomeOutcome::NoConfiguration {});
    write_status(directory.path(), "none");
    assert_eq!(home.rebuild(), HomeOutcome::NoConfiguration {});
    write_status(directory.path(), "active");
    assert_eq!(home.rebuild(), HomeOutcome::Current {});
    write_status(directory.path(), "confused");
    assert_eq!(home.rebuild(), HomeOutcome::Failed {});
    assert_eq!(unit.runs.load(Ordering::SeqCst), 0);
}

#[test]
fn a_rebuild_reports_what_the_images_rebuild_did() {
    for (before, writes, failing, outcome) in [
        (
            "needs-switch",
            Some("active"),
            false,
            HomeOutcome::Rebuilt {},
        ),
        (
            "switch-failed",
            Some("active"),
            false,
            HomeOutcome::Rebuilt {},
        ),
        (
            "switch-failed",
            Some("switch-failed"),
            true,
            HomeOutcome::Failed {},
        ),
        // It ran to its end without switching: no `home/flake.nix`.
        ("needs-switch", None, false, HomeOutcome::NoConfiguration {}),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let unit = FakeHomeManager::default();
        let status = write_status(directory.path(), before);
        *unit.writes.lock().unwrap() = writes.map(|word| (status.clone(), word));
        unit.failing.store(failing, Ordering::SeqCst);
        let home = agent_home(directory.path(), unit.clone());

        assert_eq!(home.rebuild(), outcome, "{before} {writes:?}");
        assert_eq!(unit.runs.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn a_rebuild_while_the_boots_runs_is_busy() {
    let directory = tempfile::tempdir().unwrap();
    let unit = FakeHomeManager::default();
    unit.running.store(true, Ordering::SeqCst);
    write_status(directory.path(), "needs-switch");
    let home = agent_home(directory.path(), unit.clone());

    assert_eq!(home.rebuild(), HomeOutcome::Busy {});
    assert_eq!(unit.runs.load(Ordering::SeqCst), 0);
}

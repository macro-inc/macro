use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;

use super::*;
use crate::computers::screen::tunnel::GuestProgram;

const COMPUTER: ComputerId = ComputerId::new_from_uuid(uuid::Uuid::from_u128(0xC1));

/// Runs the check with this machine's `sh`, on `marks` in place of the
/// guest's directory.
struct LocalShell {
    marks: PathBuf,
}

impl GuestExec for LocalShell {
    fn exec<'a>(
        &'a self,
        _computer: ComputerId,
        argv: &'a [&'a str],
    ) -> Pin<Box<dyn Future<Output = Result<GuestProgram, TunnelError>> + Send + 'a>> {
        Box::pin(async move {
            let (program, args) = argv.split_first().unwrap();
            let mut args = args.to_vec();
            let marks = self.marks.to_string_lossy().into_owned();
            *args.last_mut().unwrap() = marks.as_str();
            let mut child = tokio::process::Command::new(program)
                .args(&args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let stdin = child.stdin.take().unwrap();
            let stdout = child.stdout.take().unwrap();
            Ok(GuestProgram {
                stdin: Box::pin(stdin),
                stdout: Box::pin(stdout),
                exit: Box::pin(async move {
                    let status = child.wait().await.map_err(|error| error.to_string())?;
                    Ok(status.code().unwrap_or(-1))
                }),
            })
        })
    }
}

/// A guest whose check answers `answer` with exit `code`.
struct Answering {
    answer: &'static str,
    code: i32,
}

impl GuestExec for Answering {
    fn exec<'a>(
        &'a self,
        _computer: ComputerId,
        _argv: &'a [&'a str],
    ) -> Pin<Box<dyn Future<Output = Result<GuestProgram, TunnelError>> + Send + 'a>> {
        let code = self.code;
        Box::pin(async move {
            Ok(GuestProgram {
                stdin: Box::pin(tokio::io::sink()),
                stdout: Box::pin(std::io::Cursor::new(self.answer.as_bytes().to_vec())),
                exit: Box::pin(async move { Ok(code) }),
            })
        })
    }
}

#[tokio::test]
async fn a_mark_held_by_a_live_process_is_a_secret_and_a_dead_ones_mark_is_not() {
    let marks = tempfile::tempdir().unwrap();
    let secrets = GuestClipboardSecrets::new(Arc::new(LocalShell {
        marks: marks.path().to_path_buf(),
    }));
    assert_eq!(secrets.state(COMPUTER).await, ClipboardState::Clear);

    // A process that ended without removing its mark.
    let mut gone = std::process::Command::new("true").spawn().unwrap();
    let gone_pid = gone.id();
    gone.wait().unwrap();
    std::fs::write(marks.path().join(gone_pid.to_string()), "").unwrap();
    assert_eq!(secrets.state(COMPUTER).await, ClipboardState::Clear);

    std::fs::write(marks.path().join(std::process::id().to_string()), "").unwrap();
    assert_eq!(secrets.state(COMPUTER).await, ClipboardState::Secret);
}

#[tokio::test]
async fn no_marks_directory_is_clear() {
    let marks = tempfile::tempdir().unwrap();
    let secrets = GuestClipboardSecrets::new(Arc::new(LocalShell {
        marks: marks.path().join("missing"),
    }));
    assert_eq!(secrets.state(COMPUTER).await, ClipboardState::Clear);
}

#[tokio::test]
async fn a_check_that_fails_or_says_something_else_is_unknown() {
    for (answer, code) in [("clear\n", 1), ("maybe\n", 0), ("", 0)] {
        let secrets = GuestClipboardSecrets::new(Arc::new(Answering { answer, code }));
        assert_eq!(
            secrets.state(COMPUTER).await,
            ClipboardState::Unknown,
            "{answer:?} exit {code}"
        );
    }
}

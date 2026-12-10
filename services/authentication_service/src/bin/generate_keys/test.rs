use super::*;

use std::cell::RefCell;
use std::io::Cursor;
use std::path::PathBuf;

use crate::core::{GeneratedKeyBundle, OutputDir, OutputFilePaths, TargetInspection};

struct FakeStore {
    inspection: TargetInspection,
    writes: RefCell<Vec<(PathBuf, bool, &'static str)>>,
}

impl FakeStore {
    fn new(inspection: TargetInspection) -> Self {
        Self {
            inspection,
            writes: RefCell::new(Vec::new()),
        }
    }
}

impl KeyOutputStore for FakeStore {
    fn inspect(&self, _output_dir: &OutputDir) -> Result<TargetInspection, StoreError> {
        Ok(self.inspection.clone())
    }

    fn write_bundle(
        &self,
        output_dir: &OutputDir,
        bundle: &GeneratedKeyBundle,
        overwrite: bool,
    ) -> Result<OutputFilePaths, StoreError> {
        self.writes
            .borrow_mut()
            .push((output_dir.as_path().to_path_buf(), overwrite, bundle.kid));
        Ok(output_dir.target_paths())
    }
}

#[test]
fn interactive_confirmation_allows_prod_when_confirmed_and_refuses_on_denial() {
    let cli = Cli::try_parse_from(["generate_keys", "--env", "prod", "--output-dir", "./out"])
        .expect("parse prod cli");

    let denied_store = FakeStore::new(TargetInspection::default());
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = run_with_io(
        &cli,
        &denied_store,
        true,
        Cursor::new(b"n\n"),
        &mut stdout,
        &mut stderr,
    )
    .expect("run_with_io returns Ok(Refused)");
    assert_eq!(outcome, Outcome::Refused);
    assert!(stdout.is_empty());
    assert!(denied_store.writes.borrow().is_empty());
    let stderr_text = String::from_utf8(stderr).expect("utf8");
    assert!(
        stderr_text.contains("generate_keys refused:"),
        "{stderr_text}"
    );

    let accepted_store = FakeStore::new(TargetInspection::default());
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = run_with_io(
        &cli,
        &accepted_store,
        true,
        Cursor::new(b"yes\n"),
        &mut stdout,
        &mut stderr,
    )
    .expect("run_with_io returns Ok(Generated)");
    assert_eq!(outcome, Outcome::Generated);
    assert_eq!(accepted_store.writes.borrow().len(), 1);
    assert_eq!(
        accepted_store.writes.borrow()[0].2,
        "macro_access_token_prod"
    );
    let stdout_text = String::from_utf8(stdout).expect("utf8");
    assert!(
        stdout_text.contains("macro_access_token_prod"),
        "{stdout_text}"
    );
    assert!(
        !stdout_text.contains("BEGIN RSA PRIVATE KEY"),
        "{stdout_text}"
    );
}

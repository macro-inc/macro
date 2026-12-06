use chrono::TimeZone;

use super::*;

/// A brain's record: the runtime's manifest with the teammate's answer.
const RECORD: &str = "---
number: 2
title: Rename a key
why: The runtime reads the new name.
owner_message: May I rename one key in my screen settings?
touches: [config/screen.json]
reversible: true
status: applied
decided_at: 2026-12-02T10:00:00Z
decided_by: agent
reason: null
commit: abc123
---

The explanation.
";

fn file(number: u32) -> ManifestFile {
    ManifestFile {
        number: MigrationNumber::new(number).unwrap(),
        blob_sha: "blob".to_owned(),
    }
}

#[test]
fn folders_are_the_zero_padded_number() {
    assert_eq!(MigrationNumber::from_folder("02").unwrap().get(), 2);
    assert_eq!(MigrationNumber::from_folder("100").unwrap().get(), 100);
    assert!(MigrationNumber::from_folder("2").is_err());
    assert!(MigrationNumber::from_folder("002").is_err());
    assert!(MigrationNumber::from_folder("00").is_err());
    assert!(MigrationNumber::from_folder("ab").is_err());
    assert_eq!(MigrationNumber::new(7).unwrap().to_string(), "07");
}

#[test]
fn a_record_is_its_answer() {
    let row = index_row(&file(2), RECORD.as_bytes()).unwrap();
    assert_eq!(
        row,
        IndexedMigration {
            number: MigrationNumber::new(2).unwrap(),
            status: MigrationStatus::Applied,
            decided_at: Utc.with_ymd_and_hms(2026, 12, 2, 10, 0, 0).unwrap(),
            decided_by: Some("agent".to_owned()),
            reason: None,
            commit_sha: Some("abc123".to_owned()),
            manifest_blob: "blob".to_owned(),
        }
    );
}

#[test]
fn a_record_in_another_folder_or_without_an_answer_is_left_out() {
    assert!(matches!(
        index_row(&file(3), RECORD.as_bytes()),
        Err(ManifestError::WrongNumber { .. })
    ));
    let unanswered = RECORD.replace("status: applied\n", "");
    assert!(matches!(
        index_row(&file(2), unanswered.as_bytes()),
        Err(ManifestError::Yaml(_))
    ));
    let requested = RECORD.replace("status: applied", "status: requested");
    assert!(matches!(
        index_row(&file(2), requested.as_bytes()),
        Err(ManifestError::Yaml(_))
    ));
    assert!(matches!(
        index_row(&file(2), b"# Just markdown\n"),
        Err(ManifestError::NoFrontmatter)
    ));
    assert!(matches!(
        index_row(&file(2), &[0xff, 0xfe]),
        Err(ManifestError::NoFrontmatter)
    ));
}

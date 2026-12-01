use chrono::TimeZone;

use super::*;

const SOURCE: &str = "---
number: 2
title: Rename a key
why: The runtime reads the new name.
touches: [config/screen.json]
ask_owner: true
reversible: true
---

The explanation.
";

fn at(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 2, hour, 0, 0).unwrap()
}

fn embedded(folder: &'static str, manifest: &'static str) -> EmbeddedMigration {
    EmbeddedMigration {
        folder,
        manifest,
        program: "export const apply = async () => false;\n",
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
    let number = MigrationNumber::new(7).unwrap();
    assert_eq!(number.manifest_path(), ".migrations/07/MIGRATION.md");
    assert_eq!(number.program_path(), ".migrations/07/main.ts");
}

#[test]
fn asking_sets_status_and_time_and_keeps_the_rest() {
    let asked = requested_manifest(SOURCE, at(10)).unwrap();
    assert_eq!(
        asked,
        "---
number: 2
title: Rename a key
why: The runtime reads the new name.
touches:
- config/screen.json
ask_owner: true
reversible: true
status: requested
requested_at: 2026-12-02T10:00:00Z
---

The explanation.
"
    );
    let manifest = parse_manifest(&asked).unwrap();
    assert_eq!(manifest.status, Some(MigrationStatus::Requested));
    assert_eq!(manifest.requested_at, Some(at(10)));
}

#[test]
fn asking_again_drops_an_earlier_answer() {
    let answered = SOURCE.replace(
        "reversible: true\n",
        "reversible: true\nstatus: declined\nreason: no\ndecided_at: 2026-12-01T10:00:00Z\n",
    );
    let manifest = parse_manifest(&requested_manifest(&answered, at(11)).unwrap()).unwrap();
    assert_eq!(manifest.status, Some(MigrationStatus::Requested));
    assert_eq!(manifest.reason, None);
    assert_eq!(manifest.decided_at, None);
}

#[test]
fn a_reminder_changes_only_requested_at_and_only_while_waiting() {
    let asked = requested_manifest(SOURCE, at(10)).unwrap();
    let reminded = reminded_manifest(&asked, at(12)).unwrap();
    assert_eq!(
        reminded,
        asked.replace("2026-12-02T10:00:00Z", "2026-12-02T12:00:00Z")
    );

    let applied = asked.replace("status: requested", "status: applied");
    assert!(matches!(
        reminded_manifest(&applied, at(12)),
        Err(ManifestError::NotWaiting(MigrationStatus::Applied))
    ));
    assert!(matches!(
        reminded_manifest(SOURCE, at(12)),
        Err(ManifestError::NotAsked)
    ));
}

#[test]
fn a_manifest_without_frontmatter_is_refused() {
    assert!(matches!(
        parse_manifest("# Just markdown\n"),
        Err(ManifestError::NoFrontmatter)
    ));
    assert!(matches!(
        parse_manifest("---\nnumber: [\n---\n"),
        Err(ManifestError::Yaml(_))
    ));
}

#[test]
fn the_catalog_checks_every_source_migration() {
    let catalog = MigrationCatalog::new(&[embedded("02", SOURCE)]).unwrap();
    let migration = catalog.get(MigrationNumber::new(2).unwrap()).unwrap();
    assert_eq!(migration.manifest.touches, ["config/screen.json"]);

    assert!(matches!(
        MigrationCatalog::new(&[embedded("2", SOURCE)]),
        Err(CatalogError::Folder(_))
    ));
    assert!(matches!(
        MigrationCatalog::new(&[embedded("03", SOURCE)]),
        Err(CatalogError::Manifest {
            source: ManifestError::WrongNumber { .. },
            ..
        })
    ));
    let with_state: &'static str = Box::leak(
        SOURCE
            .replace("reversible: true\n", "reversible: true\nstatus: applied\n")
            .into_boxed_str(),
    );
    assert!(matches!(
        MigrationCatalog::new(&[embedded("02", with_state)]),
        Err(CatalogError::SourceState(_))
    ));
    let no_touches: &'static str = Box::leak(
        SOURCE
            .replace("[config/screen.json]", "[]")
            .into_boxed_str(),
    );
    assert!(matches!(
        MigrationCatalog::new(&[embedded("02", no_touches)]),
        Err(CatalogError::NoTouches(_))
    ));
}

#[test]
fn the_build_s_migrations_are_a_valid_catalog() {
    MigrationCatalog::new(BRAIN_MIGRATIONS).unwrap();
}

#[test]
fn an_index_row_comes_from_an_asked_manifest_in_its_own_folder() {
    let asked = requested_manifest(SOURCE, at(10)).unwrap();
    let file = ManifestFile {
        number: MigrationNumber::new(2).unwrap(),
        blob_sha: "blob".to_owned(),
    };
    let row = index_row(&file, asked.as_bytes()).unwrap();
    assert_eq!(row.status, MigrationStatus::Requested);
    assert_eq!(row.requested_at, at(10));
    assert_eq!(row.manifest_blob, "blob");

    let elsewhere = ManifestFile {
        number: MigrationNumber::new(3).unwrap(),
        blob_sha: "blob".to_owned(),
    };
    assert!(matches!(
        index_row(&elsewhere, asked.as_bytes()),
        Err(ManifestError::WrongNumber { .. })
    ));
    assert!(matches!(
        index_row(&file, SOURCE.as_bytes()),
        Err(ManifestError::NotAsked)
    ));
}

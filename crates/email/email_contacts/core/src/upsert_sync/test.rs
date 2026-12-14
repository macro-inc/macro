use super::*;
use chrono::Utc;
use std::sync::Mutex;

#[derive(Debug, thiserror::Error)]
#[error("fake storage failure")]
struct FakeError;

#[derive(Default)]
struct FakeRows {
    existing: Vec<ExistingContact>,
    written: Mutex<Option<SyncedContactColumns>>,
}

impl SyncedContactRows for FakeRows {
    type Err = FakeError;

    async fn fetch_existing_contacts(
        &self,
        _link_ids: &[Uuid],
        _email_addresses: &[String],
    ) -> Result<Vec<ExistingContact>, FakeError> {
        Ok(self.existing.clone())
    }

    async fn upsert_synced_contacts(
        &self,
        contacts: &SyncedContactColumns,
    ) -> Result<u64, FakeError> {
        *self.written.lock().unwrap() = Some(contacts.clone());
        Ok(contacts.ids.len() as u64)
    }
}

fn contact(email: Option<&str>, name: Option<&str>) -> db::contact::Contact {
    db::contact::Contact {
        id: Uuid::now_v7(),
        link_id: Uuid::nil(),
        name: name.map(str::to_string),
        email_address: email.map(str::to_string),
        original_photo_url: None,
        sfs_photo_url: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

#[test]
fn only_usable_addresses_are_stored_lowercased() {
    let too_long = format!("{}@example.com", "a".repeat(MAX_SYNCED_EMAIL_LEN));
    let just_fits = format!("{}@x.co", "b".repeat(MAX_SYNCED_EMAIL_LEN - 6));
    assert_eq!(just_fits.len(), MAX_SYNCED_EMAIL_LEN - 1);

    let columns = synced_contact_columns(&[
        contact(Some("Alice@Example.com"), Some("Alice")),
        contact(None, Some("No Address")),
        contact(Some("   "), Some("Blank")),
        contact(Some(&too_long), None),
        contact(Some(&just_fits), None),
    ]);

    assert_eq!(
        columns.email_addresses,
        vec!["alice@example.com".to_string(), just_fits]
    );
    assert_eq!(columns.names, vec![Some("Alice".to_string()), None]);
    assert_eq!(columns.ids.len(), 2);
    assert_eq!(columns.link_ids.len(), 2);
}

#[test]
fn a_supplied_different_name_is_a_rename_and_a_missing_one_is_not() {
    let renamed = Uuid::now_v7();
    let kept = Uuid::now_v7();
    let unchanged = Uuid::now_v7();
    let named = Uuid::now_v7();
    let columns = synced_contact_columns(&[
        contact(Some("renamed@example.com"), Some("New")),
        contact(Some("kept@example.com"), None),
        contact(Some("unchanged@example.com"), Some("Same")),
        contact(Some("named@example.com"), Some("First Name")),
        contact(Some("new@example.com"), Some("Brand New")),
    ]);
    let existing = vec![
        ExistingContact {
            id: renamed,
            email_address: "renamed@example.com".to_string(),
            name: Some("Old".to_string()),
        },
        ExistingContact {
            id: kept,
            email_address: "kept@example.com".to_string(),
            name: Some("Kept".to_string()),
        },
        ExistingContact {
            id: unchanged,
            email_address: "unchanged@example.com".to_string(),
            name: Some("Same".to_string()),
        },
        ExistingContact {
            id: named,
            email_address: "named@example.com".to_string(),
            name: None,
        },
    ];

    assert_eq!(
        renamed_contact_ids(&columns, existing),
        vec![renamed, named]
    );
}

#[tokio::test]
async fn nothing_usable_writes_nothing() {
    let rows = FakeRows::default();

    assert_eq!(upsert_contacts(&rows, &[]).await.unwrap(), (0, Vec::new()));
    assert_eq!(
        upsert_contacts(&rows, &[contact(Some(""), Some("Blank"))])
            .await
            .unwrap(),
        (0, Vec::new())
    );
    assert!(rows.written.lock().unwrap().is_none());
}

#[tokio::test]
async fn usable_contacts_are_written_and_renames_reported() {
    let existing = Uuid::now_v7();
    let rows = FakeRows {
        existing: vec![ExistingContact {
            id: existing,
            email_address: "alice@example.com".to_string(),
            name: Some("Old Alice".to_string()),
        }],
        ..Default::default()
    };

    let (affected, renamed) = upsert_contacts(
        &rows,
        &[
            contact(Some("ALICE@example.com"), Some("New Alice")),
            contact(Some("bob@example.com"), None),
        ],
    )
    .await
    .unwrap();

    assert_eq!(affected, 2);
    assert_eq!(renamed, vec![existing]);
    let written = rows.written.lock().unwrap().clone().unwrap();
    assert_eq!(
        written.email_addresses,
        vec![
            "alice@example.com".to_string(),
            "bob@example.com".to_string()
        ]
    );
}

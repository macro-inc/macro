use super::*;
use chrono::Utc;
use std::sync::Mutex;

#[derive(Debug, thiserror::Error)]
#[error("fake storage failure")]
struct FakeError;

/// In-memory `email_contacts` for one link. `stolen` addresses are inserted
/// by a concurrent writer between this call's insert and its re-read.
#[derive(Default)]
struct FakeRows {
    contacts: Mutex<Vec<(Uuid, String, Option<String>)>>,
    stolen: Vec<String>,
    calls: Mutex<Vec<&'static str>>,
    name_updates: Mutex<Vec<(Uuid, String)>>,
}

impl FakeRows {
    fn with_contact(self, id: Uuid, email: &str, name: Option<&str>) -> Self {
        self.contacts
            .lock()
            .unwrap()
            .push((id, email.to_string(), name.map(str::to_string)));
        self
    }

    fn calls(&self) -> Vec<&'static str> {
        self.calls.lock().unwrap().clone()
    }

    fn id_of(&self, email: &str) -> Option<Uuid> {
        self.contacts
            .lock()
            .unwrap()
            .iter()
            .find(|(_, e, _)| e == email)
            .map(|(id, _, _)| *id)
    }

    fn name_of(&self, email: &str) -> Option<String> {
        self.contacts
            .lock()
            .unwrap()
            .iter()
            .find(|(_, e, _)| e == email)
            .and_then(|(_, _, name)| name.clone())
    }
}

impl MessageContactRows for FakeRows {
    type Err = FakeError;

    async fn fetch_contacts_by_emails(
        &self,
        _link_id: Uuid,
        emails: &[String],
    ) -> Result<Vec<FetchedAddressId>, FakeError> {
        self.calls.lock().unwrap().push("fetch");
        Ok(self
            .contacts
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, email, _)| emails.contains(email))
            .map(|(id, email, _)| FetchedAddressId {
                id: *id,
                email_address: email.clone(),
            })
            .collect())
    }

    async fn update_missing_contact_names(
        &self,
        updates: &[(Uuid, String)],
    ) -> Result<(), FakeError> {
        self.calls.lock().unwrap().push("update_names");
        self.name_updates
            .lock()
            .unwrap()
            .extend(updates.iter().cloned());
        let mut contacts = self.contacts.lock().unwrap();
        for (id, name) in updates {
            if let Some(contact) = contacts.iter_mut().find(|(cid, _, _)| cid == id)
                && contact.2.is_none()
            {
                contact.2 = Some(name.clone());
            }
        }
        Ok(())
    }

    async fn insert_new_contacts(
        &self,
        contacts: &[ContactPhotoless],
    ) -> Result<Vec<FetchedAddressId>, FakeError> {
        self.calls.lock().unwrap().push("insert");
        let mut stored = self.contacts.lock().unwrap();
        let mut inserted = Vec::new();
        for contact in contacts {
            if self.stolen.contains(&contact.email_address) {
                // Another writer claimed the key first; this insert returns nothing.
                stored.push((
                    Uuid::now_v7(),
                    contact.email_address.clone(),
                    contact.name.clone(),
                ));
                continue;
            }
            stored.push((
                contact.id,
                contact.email_address.clone(),
                contact.name.clone(),
            ));
            inserted.push(FetchedAddressId {
                id: contact.id,
                email_address: contact.email_address.clone(),
            });
        }
        Ok(inserted)
    }
}

fn addr(email: &str, name: Option<&str>) -> address::EmailAddress {
    address::EmailAddress {
        id: Uuid::nil(),
        email_address: email.to_string(),
        name: name.map(str::to_string),
        created_at: Utc::now(),
    }
}

#[tokio::test]
async fn no_addresses_touch_no_rows() {
    let rows = FakeRows::default();

    let upserted = parse_and_upsert_message_contacts(
        &rows,
        Uuid::now_v7(),
        address::ParsedAddresses::default(),
    )
    .await
    .unwrap();

    assert!(upserted.from_contact_id.is_none());
    assert!(upserted.recipients.is_empty());
    assert!(rows.calls().is_empty());
}

#[tokio::test]
async fn one_contact_per_lowercased_address_and_the_first_name_wins() {
    let rows = FakeRows::default();
    let addresses = address::ParsedAddresses {
        from: Some(addr("Alice@Example.com", Some("Alice From"))),
        to: vec![addr("alice@example.com", Some("Alice To"))],
        cc: vec![addr("bob@example.com", None)],
        bcc: vec![],
    };

    let upserted = parse_and_upsert_message_contacts(&rows, Uuid::now_v7(), addresses)
        .await
        .unwrap();

    assert_eq!(rows.calls(), vec!["fetch", "insert"]);
    assert_eq!(rows.contacts.lock().unwrap().len(), 2);
    assert_eq!(
        rows.name_of("alice@example.com").as_deref(),
        Some("Alice From")
    );

    let alice = rows.id_of("alice@example.com").unwrap();
    let bob = rows.id_of("bob@example.com").unwrap();
    assert_eq!(upserted.from_contact_id, Some(alice));
    let recipients: Vec<_> = upserted
        .recipients
        .iter()
        .map(|r| (r.contact_id, r.recipient_type.clone(), r.name.clone()))
        .collect();
    assert_eq!(
        recipients,
        vec![
            (
                alice,
                address::EmailRecipientType::To,
                Some("Alice To".to_string())
            ),
            (bob, address::EmailRecipientType::Cc, None),
        ]
    );
}

#[tokio::test]
async fn an_existing_contact_keeps_its_id_and_only_gains_a_missing_name() {
    let existing = Uuid::now_v7();
    let rows = FakeRows::default().with_contact(existing, "carol@example.com", None);
    let addresses = address::ParsedAddresses {
        from: Some(addr("carol@example.com", Some("Carol"))),
        ..Default::default()
    };

    let upserted = parse_and_upsert_message_contacts(&rows, Uuid::now_v7(), addresses)
        .await
        .unwrap();

    assert_eq!(upserted.from_contact_id, Some(existing));
    assert_eq!(rows.calls(), vec!["fetch", "update_names"]);
    assert_eq!(
        *rows.name_updates.lock().unwrap(),
        vec![(existing, "Carol".to_string())]
    );
}

#[tokio::test]
async fn names_are_normalized_before_they_are_stored() {
    let rows = FakeRows::default();
    let addresses = address::ParsedAddresses {
        from: Some(addr("dave@example.com", Some("dave@example.com"))),
        to: vec![addr("noreply@example.com", Some("Example"))],
        ..Default::default()
    };

    parse_and_upsert_message_contacts(&rows, Uuid::now_v7(), addresses)
        .await
        .unwrap();

    assert_eq!(rows.name_of("dave@example.com"), None);
    assert_eq!(rows.name_of("noreply@example.com"), None);
}

#[tokio::test]
async fn an_address_a_concurrent_writer_inserted_is_read_back() {
    let rows = FakeRows {
        stolen: vec!["erin@example.com".to_string()],
        ..Default::default()
    };
    let addresses = address::ParsedAddresses {
        to: vec![addr("erin@example.com", Some("Erin"))],
        ..Default::default()
    };

    let upserted = parse_and_upsert_message_contacts(&rows, Uuid::now_v7(), addresses)
        .await
        .unwrap();

    assert_eq!(rows.calls(), vec!["fetch", "insert", "fetch"]);
    assert_eq!(
        upserted.recipients.first().map(|r| r.contact_id),
        rows.id_of("erin@example.com")
    );
}

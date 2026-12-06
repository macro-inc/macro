use super::*;
use imap_engine::domain::models::{Endpoint, GrantGeneration, SyncGeneration, TlsMode};
use std::sync::Mutex;

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|owner@example.com".to_string()).unwrap()
}

fn binding() -> Binding {
    Binding {
        link_id: Uuid::from_u128(4),
        sync_generation: SyncGeneration::new(7),
        grant_generation: GrantGeneration::new(3),
    }
}

fn name(raw: &str) -> SenderDisplayName {
    SenderDisplayName::parse(raw).unwrap().unwrap()
}

#[test]
fn only_an_active_imap_link_owner_receives_its_exact_binding() {
    let delegate = MacroUserIdStr::try_from("macro|delegate@example.com".to_string()).unwrap();
    let access = |uses_imap, active| ImapSettingsAccess {
        owner: owner(),
        uses_imap,
        active,
        binding: binding(),
        sender_name: None,
    };
    assert_eq!(
        access(true, true).authorize(&owner()).unwrap().binding,
        binding()
    );
    for result in [
        access(true, true).authorize(&delegate),
        access(false, true).authorize(&owner()),
        access(true, false).authorize(&owner()),
    ] {
        assert!(matches!(
            result,
            Err(ImapConnectionError::Provider(Error::NotFound))
        ));
    }
}

/// One mailbox: its saved name and folder revision, and every engine write.
#[derive(Default)]
struct Mailbox {
    name: Mutex<Option<SenderDisplayName>>,
    folder_writes: Mutex<Vec<UpdateFolderSettings>>,
}

impl ImapSettingsAccessRepository for &Mailbox {
    async fn settings_access(
        &self,
        _link: Uuid,
    ) -> Result<Option<ImapSettingsAccess>, ImapConnectionError> {
        Ok(Some(ImapSettingsAccess {
            owner: owner(),
            uses_imap: true,
            active: true,
            binding: binding(),
            sender_name: self.name.lock().unwrap().clone(),
        }))
    }
    async fn set_sender_name(
        &self,
        _link: Uuid,
        name: Option<&SenderDisplayName>,
    ) -> Result<(), ImapConnectionError> {
        *self.name.lock().unwrap() = name.cloned();
        Ok(())
    }
}

fn mail_settings(revision: i64) -> AccountMailSettings {
    let endpoint = Endpoint {
        host: "imap.example.net".into(),
        port: 993,
        username: "owner".into(),
        tls: TlsMode::Implicit,
    };
    AccountMailSettings {
        features: None,
        imap: endpoint.clone(),
        smtp: endpoint,
        revision,
        provider: None,
        help_url: None,
        folders: Vec::new(),
    }
}

impl ImapSettingsGateway for &Mailbox {
    async fn settings(
        &self,
        _binding: Binding,
    ) -> Result<AccountMailSettings, ImapConnectionError> {
        Ok(mail_settings(
            self.folder_writes.lock().unwrap().len() as i64
        ))
    }
    async fn update_settings(
        &self,
        _binding: Binding,
        change: &UpdateFolderSettings,
    ) -> Result<AccountMailSettings, ImapConnectionError> {
        let mut writes = self.folder_writes.lock().unwrap();
        writes.push(change.clone());
        Ok(mail_settings(writes.len() as i64))
    }
}

fn service(mailbox: &Mailbox) -> ImapConnectionService<&Mailbox, &Mailbox, ()> {
    ImapConnectionService {
        repository: mailbox,
        gateway: mailbox,
        enrollment: (),
    }
}

fn edit(json: serde_json::Value) -> UpdateImapMailboxSettings {
    serde_json::from_value(json).unwrap()
}

#[tokio::test]
async fn a_name_only_edit_keeps_folder_choices() {
    let mailbox = Mailbox::default();
    let saved = service(&mailbox)
        .edit_mail_settings(
            &owner(),
            binding().link_id,
            &edit(serde_json::json!({
                "displayName": "  Ada Lovelace "
            })),
        )
        .await
        .unwrap();
    assert_eq!(saved.display_name, Some(name("Ada Lovelace")));
    assert!(mailbox.folder_writes.lock().unwrap().is_empty());
    assert_eq!(saved.mail.revision, 0);
}

#[tokio::test]
async fn a_folder_only_edit_keeps_the_name() {
    let mailbox = Mailbox {
        name: Mutex::new(Some(name("Ada"))),
        ..Default::default()
    };
    let saved = service(&mailbox)
        .edit_mail_settings(
            &owner(),
            binding().link_id,
            &edit(serde_json::json!({
                "expectedRevision": 0,
                "roleOverrides": {},
                "excludedFolderIds": []
            })),
        )
        .await
        .unwrap();
    assert_eq!(saved.display_name, Some(name("Ada")));
    assert_eq!(*mailbox.name.lock().unwrap(), Some(name("Ada")));
    assert_eq!(mailbox.folder_writes.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn null_or_blank_clears_the_name() {
    for clear in [serde_json::Value::Null, serde_json::json!("   ")] {
        let mailbox = Mailbox {
            name: Mutex::new(Some(name("Ada"))),
            ..Default::default()
        };
        let saved = service(&mailbox)
            .edit_mail_settings(
                &owner(),
                binding().link_id,
                &edit(serde_json::json!({
                    "displayName": clear
                })),
            )
            .await
            .unwrap();
        assert_eq!(saved.display_name, None);
        assert_eq!(*mailbox.name.lock().unwrap(), None);
    }
}

#[tokio::test]
async fn partial_folder_fields_are_refused_before_any_write() {
    let mailbox = Mailbox::default();
    let result = service(&mailbox)
        .edit_mail_settings(
            &owner(),
            binding().link_id,
            &edit(serde_json::json!({
                "expectedRevision": 0,
                "displayName": "Ada"
            })),
        )
        .await;
    assert!(matches!(
        result,
        Err(ImapConnectionError::Provider(Error::Invalid))
    ));
    assert_eq!(*mailbox.name.lock().unwrap(), None);
}

#[test]
fn an_invalid_name_is_refused_when_the_request_is_read() {
    assert!(
        serde_json::from_value::<UpdateImapMailboxSettings>(serde_json::json!({
            "displayName": "Ada\r\nBcc: victim@example.com"
        }))
        .is_err()
    );
}

#[test]
fn settings_carry_the_engine_fields_and_the_name_at_one_level() {
    let json = serde_json::to_value(ImapMailboxSettings {
        mail: mail_settings(2),
        display_name: Some(name("Zoë")),
    })
    .unwrap();
    assert_eq!(json["revision"], 2);
    assert_eq!(json["displayName"], "Zoë");
}

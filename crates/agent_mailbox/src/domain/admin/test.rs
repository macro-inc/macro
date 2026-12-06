use macro_user_id::cowlike::CowLike;

use super::*;
use crate::domain::service::test::FakeProvider;

fn at(time: &str) -> DateTime<Utc> {
    time.parse().unwrap()
}

fn mailbox(id: &str, owner: Option<&str>, created: &str) -> ProviderMailbox {
    ProviderMailbox {
        id: ProviderMailboxId(id.to_owned()),
        owner: owner.map(str::to_owned),
        created_at: Some(at(created)),
        message_count: Some(0),
    }
}

#[test]
fn a_mailbox_is_this_envs_by_its_row_and_an_orphan_only_by_its_own_tag_and_age() {
    let ada = MacroUserIdStr::parse_from_str("macro|ada@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let recorded = vec![(ProviderMailboxId("recorded".to_owned()), ada.clone())];
    let now = at("2026-12-02T12:00:00Z");
    let place = |mailbox: &ProviderMailbox| place(mailbox, &recorded, "dev", now);

    assert_eq!(
        place(&mailbox("recorded", Some("prod"), "2026-12-01T00:00:00Z")),
        Ownership::Recorded(ada),
        "a row of this environment wins over any tag"
    );
    assert_eq!(
        place(&mailbox("lost", Some("dev"), "2026-12-02T11:00:00Z")),
        Ownership::Orphan
    );
    assert_eq!(
        place(&mailbox("new", Some("dev"), "2026-12-02T11:55:00Z")),
        Ownership::Recording,
        "a create may still be recording a mailbox minutes old"
    );
    assert_eq!(
        place(&mailbox("theirs", Some("prod"), "2026-12-01T00:00:00Z")),
        Ownership::OtherEnvironment("prod".to_owned())
    );
    assert_eq!(
        place(&mailbox("old", None, "2026-11-01T00:00:00Z")),
        Ownership::Untagged,
        "an untagged mailbox may be another environment's"
    );
}

/// This environment's records in memory: recorded mailboxes, seated agents
/// and every release.
#[derive(Default)]
pub(crate) struct FakeRecords {
    pub(crate) recorded: Vec<(ProviderMailboxId, MacroUserIdStr<'static>)>,
    pub(crate) seated: Vec<MacroUserIdStr<'static>>,
    pub(crate) released: std::sync::Mutex<Vec<MacroUserIdStr<'static>>>,
}

impl AgentMailboxRecords for FakeRecords {
    async fn recorded(
        &self,
    ) -> Result<Vec<(ProviderMailboxId, MacroUserIdStr<'static>)>, AgentMailboxError> {
        Ok(self.recorded.clone())
    }

    async fn seated(&self, agent: &MacroUserIdStr<'_>) -> Result<bool, AgentMailboxError> {
        Ok(self.seated.iter().any(|seated| seated == agent))
    }

    async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), AgentMailboxError> {
        self.released
            .lock()
            .unwrap()
            .push(agent.clone().into_owned());
        Ok(())
    }
}

pub(crate) type Admin = MailboxAdmin<FakeRecords, FakeProvider>;

pub(crate) fn agent(name: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(&format!("macro|{name}@agents.macro.invalid"))
        .unwrap()
        .into_owned()
}

/// Ada's mailbox is recorded and Ben is seated; the account also holds an
/// old orphan of this environment and another environment's mailbox.
pub(crate) fn admin() -> Admin {
    MailboxAdmin::new(
        FakeRecords {
            recorded: vec![
                (ProviderMailboxId("inbox-ada".to_owned()), agent("ada")),
                (ProviderMailboxId("inbox-ben".to_owned()), agent("ben")),
            ],
            seated: vec![agent("ben")],
            ..FakeRecords::default()
        },
        FakeProvider::holding(vec![
            mailbox("inbox-ada", Some("dev"), "2026-11-01T00:00:00Z"),
            mailbox("inbox-ben", Some("dev"), "2026-11-01T00:00:00Z"),
            mailbox("lost", Some("dev"), "2026-11-01T00:00:00Z"),
            mailbox("theirs", Some("prod"), "2026-11-01T00:00:00Z"),
        ]),
        "dev".to_owned(),
    )
}

#[tokio::test]
async fn the_listing_places_every_mailbox_of_the_account() {
    let listed = admin().run(MailCommand::List {}).await.unwrap();

    let MailOutcome::Mailboxes {
        environment,
        mailboxes,
    } = listed
    else {
        panic!("not a listing: {listed:?}");
    };
    assert_eq!(environment, "dev");
    assert_eq!(
        mailboxes
            .iter()
            .map(|view| (view.id.as_str(), view.ownership.label()))
            .collect::<Vec<_>>(),
        vec![
            ("inbox-ada", "this-env"),
            ("inbox-ben", "this-env"),
            ("lost", "orphan"),
            ("theirs", "other-env"),
        ]
    );
    assert_eq!(
        mailboxes[0].ownership,
        MailboxOwnership::ThisEnvironment {
            agent: agent("ada")
        }
    );
}

#[tokio::test]
async fn a_removed_agents_mailbox_is_released_once_its_id_is_typed() {
    let admin = admin();

    let unconfirmed = admin
        .run(MailCommand::Release {
            agent: agent("ada"),
            confirm: agent("ben"),
        })
        .await;
    let released = admin
        .run(MailCommand::Release {
            agent: agent("ada"),
            confirm: agent("ada"),
        })
        .await
        .unwrap();

    assert!(matches!(unconfirmed, Err(MailboxAdminError::Unconfirmed)));
    assert_eq!(
        released,
        MailOutcome::Released {
            mailbox: "inbox-ada".to_owned()
        }
    );
    assert_eq!(*admin.records.released.lock().unwrap(), vec![agent("ada")]);
}

#[tokio::test]
async fn a_seated_agents_mailbox_is_never_released_and_an_unknown_one_is_nothing() {
    let admin = admin();

    let seated = admin
        .run(MailCommand::Release {
            agent: agent("ben"),
            confirm: agent("ben"),
        })
        .await;
    let unknown = admin
        .run(MailCommand::Release {
            agent: agent("cy"),
            confirm: agent("cy"),
        })
        .await
        .unwrap();

    assert!(matches!(seated, Err(MailboxAdminError::StillSeated)));
    assert_eq!(unknown, MailOutcome::NothingToRelease);
    assert!(admin.records.released.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_a_confirmed_orphan_is_deleted() {
    let admin = admin();

    let unconfirmed = admin
        .run(MailCommand::DeleteOrphan {
            mailbox: "lost".to_owned(),
            confirm: "los".to_owned(),
        })
        .await;
    let recorded = admin
        .run(MailCommand::DeleteOrphan {
            mailbox: "inbox-ada".to_owned(),
            confirm: "inbox-ada".to_owned(),
        })
        .await;
    let theirs = admin
        .run(MailCommand::DeleteOrphan {
            mailbox: "theirs".to_owned(),
            confirm: "theirs".to_owned(),
        })
        .await;
    let missing = admin
        .run(MailCommand::DeleteOrphan {
            mailbox: "gone".to_owned(),
            confirm: "gone".to_owned(),
        })
        .await;
    let deleted = admin
        .run(MailCommand::DeleteOrphan {
            mailbox: "lost".to_owned(),
            confirm: "lost".to_owned(),
        })
        .await
        .unwrap();

    assert!(matches!(unconfirmed, Err(MailboxAdminError::Unconfirmed)));
    assert!(matches!(
        recorded,
        Err(MailboxAdminError::NotAnOrphan { .. })
    ));
    assert!(matches!(theirs, Err(MailboxAdminError::NotAnOrphan { .. })));
    assert!(matches!(missing, Err(MailboxAdminError::NoSuchMailbox(_))));
    assert_eq!(
        deleted,
        MailOutcome::Deleted {
            mailbox: "lost".to_owned()
        }
    );
    assert_eq!(
        admin.provider.deleted(),
        vec![ProviderMailboxId("lost".to_owned())]
    );
}

impl<Records, Provider> MailboxAdmin<Records, Provider> {
    /// Its records, for tests to read what it released.
    pub(crate) fn records(&self) -> &Records {
        &self.records
    }
}

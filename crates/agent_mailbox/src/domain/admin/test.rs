use macro_user_id::cowlike::CowLike;

use super::*;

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

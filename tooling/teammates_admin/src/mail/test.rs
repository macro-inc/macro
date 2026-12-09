use chrono::{DateTime, Utc};

use super::*;

fn at(time: &str) -> DateTime<Utc> {
    time.parse().unwrap()
}

#[test]
fn the_listing_shows_whose_each_mailbox_is_and_counts_them() {
    let ada = parse_user_id("macro|ada@agents.macro.invalid").unwrap();
    let mailboxes = vec![
        MailboxView {
            id: "inbox-ada".to_owned(),
            ownership: MailboxOwnership::ThisEnvironment { agent: ada },
            created_at: Some(at("2026-11-01T00:00:00Z")),
            message_count: Some(3),
            newest_mail: NewestMail::At {
                at: at("2026-12-01T00:00:00Z"),
            },
        },
        MailboxView {
            id: "theirs".to_owned(),
            ownership: MailboxOwnership::OtherEnvironment {
                environment: "prod".to_owned(),
            },
            created_at: None,
            message_count: None,
            newest_mail: NewestMail::Unknown,
        },
    ];

    assert_eq!(
        listing("dev", &mailboxes),
        vec![
            "environment: dev",
            "inbox-ada  this-env   macro|ada@agents.macro.invalid  created=2026-11-01T00:00:00+00:00  messages=3  newest=2026-12-01T00:00:00+00:00",
            "theirs  other-env  (prod)  created=unknown  messages=unknown  newest=unknown",
            "total 2: this-env 1, other-env 1, orphan 0, recording 0, untagged 0",
        ]
    );
}

#[test]
fn an_agent_id_is_parsed_and_anything_else_refused() {
    assert!(parse_user_id("macro|ada@agents.macro.invalid").is_ok());
    assert!(parse_user_id("ada").is_err());
}

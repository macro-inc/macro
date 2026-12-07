use chrono::{DateTime, Utc};
use macro_rpc::convert::ConversionError;
use pretty_assertions::assert_eq;
use proptest::prelude::*;
use strum::IntoEnumIterator;
use uuid::Uuid;

use super::*;

fn at(value: &str) -> DateTime<Utc> {
    value.parse().unwrap()
}

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_owned()).unwrap()
}

fn message() -> MailMessage {
    MailMessage {
        id: "msg-1".to_owned(),
        thread_id: Some("thread-1".to_owned()),
        direction: MessageDirection::Inbound,
        from: "ada@example.com".to_owned(),
        to: vec!["agent@agents.example".to_owned()],
        cc: vec![],
        subject: "Hello".to_owned(),
        text_body: Some("Hi".to_owned()),
        created_at: Some(at("2026-12-01T10:00:00Z")),
        injection_risk: InjectionRisk::Low,
    }
}

fn indexed() -> IndexedMessage {
    IndexedMessage {
        message_id: "msg-2".to_owned(),
        thread_id: None,
        direction: MessageDirection::Outbound,
        from: "agent@agents.example".to_owned(),
        to: vec!["ada@example.com".to_owned()],
        cc: vec!["bob@example.com".to_owned()],
        subject: "Re: Hello".to_owned(),
        preview: "Thanks".to_owned(),
        text_body: None,
        at: at("2026-12-01T11:00:00.5Z"),
        injection_risk: InjectionRisk::None,
        send_state: Some(SendState::Queued),
        send_at: Some(at("2026-12-01T12:00:00Z")),
    }
}

#[test]
fn every_agent_mailbox_answer_round_trips() {
    for setup in [
        MailboxSetup::Ready {
            address: "agent@agents.example".to_owned(),
        },
        MailboxSetup::Pending,
        MailboxSetup::Failed {
            reason: ProvisionFailure::TeammatesOff,
            attempts: 3,
            retry_at: at("2026-12-02T00:00:00Z"),
        },
    ] {
        let mailbox = ExistingMailbox {
            address: None,
            notice: Some("fake vendor, not live".to_owned()),
            setup,
        };
        let wire = proto::GetMailboxResponse::from(mailbox.clone());
        assert_eq!(ExistingMailbox::try_from(wire).unwrap(), mailbox);
    }

    let list = MessageList {
        messages: vec![message()],
        next_cursor: Some("next".to_owned()),
    };
    let wire = proto::ListMessagesResponse::from(list.clone());
    assert_eq!(MessageList::try_from(wire).unwrap(), list);

    let overseen = OverseenMessage {
        message: message(),
        html_body: Some("<p>Hi</p>".to_owned()),
        replyless_html_body: None,
    };
    let wire = proto::GetMessageResponse::from(overseen.clone());
    assert_eq!(OverseenMessage::try_from(wire).unwrap(), overseen);

    let page = IndexPage {
        messages: vec![indexed()],
        next: Some(IndexCursor {
            at: at("2026-12-01T11:00:00Z"),
            message_id: "msg-2".to_owned(),
        }),
    };
    let wire = proto::ListIndexedResponse::from(page.clone());
    assert_eq!(IndexPage::try_from(wire).unwrap(), page);
}

#[test]
fn every_enum_value_round_trips() {
    for reason in ProvisionFailure::iter() {
        let setup = MailboxSetup::Failed {
            reason,
            attempts: 1,
            retry_at: at("2026-12-02T00:00:00Z"),
        };
        let wire = proto::MailboxSetup::from(setup.clone());
        assert_eq!(MailboxSetup::try_from(wire).unwrap(), setup);
    }
    for direction in MessageDirection::iter() {
        for injection_risk in InjectionRisk::iter() {
            let message = MailMessage {
                direction,
                injection_risk,
                ..message()
            };
            let wire = proto::MailMessage::from(message.clone());
            assert_eq!(MailMessage::try_from(wire).unwrap(), message);
        }
    }
    for state in SendState::iter() {
        let message = IndexedMessage {
            send_state: Some(state),
            ..indexed()
        };
        let wire = proto::IndexedMessage::from(message.clone());
        assert_eq!(IndexedMessage::try_from(wire).unwrap(), message);
    }
    for reason in DraftSkipReason::iter() {
        let outcome = DraftAheadOutcome::Skipped(reason);
        let wire = proto::DraftAheadResponse::from(outcome);
        assert_eq!(DraftAheadOutcome::try_from(wire).unwrap(), outcome);
    }
}

#[test]
fn every_mail_command_and_outcome_round_trips() {
    for command in [
        MailCommand::List,
        MailCommand::Release {
            agent: user("macro|ada-1@agents.macro.invalid"),
            confirm: user("macro|ada-1@agents.macro.invalid"),
        },
        MailCommand::DeleteOrphan {
            mailbox: "mbx-1".to_owned(),
            confirm: "mbx-1".to_owned(),
        },
    ] {
        let wire = proto::RunMailCommandRequest::from(command.clone());
        assert_eq!(MailCommand::try_from(wire).unwrap(), command);
    }

    let views = [
        (
            MailboxOwnership::ThisEnvironment {
                agent: user("macro|ada-1@agents.macro.invalid"),
            },
            NewestMail::At(at("2026-12-01T09:00:00Z")),
        ),
        (
            MailboxOwnership::OtherEnvironment {
                environment: "prod".to_owned(),
            },
            NewestMail::None,
        ),
        (MailboxOwnership::Orphan, NewestMail::Unknown),
        (MailboxOwnership::Recording, NewestMail::None),
        (MailboxOwnership::Untagged, NewestMail::None),
    ]
    .into_iter()
    .map(|(ownership, newest_mail)| MailboxView {
        id: "mbx-1".to_owned(),
        ownership,
        created_at: Some(at("2026-11-01T00:00:00Z")),
        message_count: Some(7),
        newest_mail,
    })
    .collect();
    for outcome in [
        MailOutcome::Mailboxes {
            environment: "dev".to_owned(),
            mailboxes: views,
        },
        MailOutcome::NothingToRelease,
        MailOutcome::Released {
            mailbox: "mbx-1".to_owned(),
        },
        MailOutcome::Deleted {
            mailbox: "mbx-1".to_owned(),
        },
    ] {
        let wire = proto::RunMailCommandResponse::from(outcome.clone());
        assert_eq!(MailOutcome::try_from(wire).unwrap(), outcome);
    }
}

#[test]
fn every_request_round_trips() {
    let agent = user("macro|ada-1@agents.macro.invalid");
    for read in [
        RecentRead::Newest {
            limit: 10,
            snippet_chars: None,
        },
        RecentRead::Newest {
            limit: 100,
            snippet_chars: Some(500),
        },
        RecentRead::Window(InboxWindow {
            folder: RecentMailFolder::Sent,
            days: 30,
            limit: 500,
            texts: 20,
            snippet_chars: 300,
        }),
    ] {
        assert_eq!(
            recent_read(recent_messages_request(&agent, read)).unwrap(),
            (agent.clone(), read)
        );
    }

    let page = MessagePage {
        cursor: Some("c".to_owned()),
        limit: Some(50),
    };
    assert_eq!(
        agent_page(list_messages_request(&agent, page.clone())).unwrap(),
        (agent.clone(), page)
    );

    let after = Some(IndexCursor {
        at: at("2026-12-01T11:00:00Z"),
        message_id: "msg-2".to_owned(),
    });
    assert_eq!(
        agent_after(list_indexed_request(&agent, after.clone())).unwrap(),
        (agent.clone(), after)
    );
    assert_eq!(
        agent_message(message_request(&agent, "msg-1".to_owned())).unwrap(),
        (agent.clone(), "msg-1".to_owned())
    );

    let thread = Uuid::now_v7();
    assert_eq!(
        owner_thread(draft_ahead_request(&agent, thread)).unwrap(),
        (agent, thread)
    );
}

#[test]
fn a_malformed_message_is_refused_naming_its_field() {
    assert_eq!(
        agent(proto::AgentRequest {
            agent: "not an id".to_owned(),
        })
        .unwrap_err(),
        ConversionError::Invalid {
            field: "agent",
            reason: "not a macro user id".to_owned(),
        }
    );
    assert_eq!(
        agent_message(proto::MessageRequest {
            agent: "macro|ada-1@agents.macro.invalid".to_owned(),
            message_id: String::new(),
        })
        .unwrap_err(),
        ConversionError::Missing {
            field: "message_id"
        }
    );
    assert_eq!(
        agent_page(proto::ListMessagesRequest {
            agent: "macro|ada-1@agents.macro.invalid".to_owned(),
            cursor: None,
            limit: Some(256),
        })
        .unwrap_err(),
        ConversionError::Invalid {
            field: "limit",
            reason: "256 is out of range".to_owned(),
        }
    );
    assert_eq!(
        recent_read(proto::ListRecentMessagesRequest {
            user_id: "macro|ada@example.com".to_owned(),
            read: None,
        })
        .unwrap_err(),
        ConversionError::Missing { field: "read" }
    );
    assert_eq!(
        recent_read(proto::ListRecentMessagesRequest {
            user_id: "macro|ada@example.com".to_owned(),
            read: Some(proto::list_recent_messages_request::Read::Window(
                proto::WindowRead {
                    folder: proto::RecentMailFolder::Unspecified.into(),
                    days: 1,
                    limit: 1,
                    texts: 1,
                    snippet_chars: 1,
                }
            )),
        })
        .unwrap_err(),
        ConversionError::Missing { field: "folder" }
    );
    assert_eq!(
        MailCommand::try_from(proto::RunMailCommandRequest { command: None }).unwrap_err(),
        ConversionError::Missing { field: "command" }
    );
    assert!(matches!(
        owner_thread(proto::DraftAheadRequest {
            owner: "macro|ada@example.com".to_owned(),
            thread_id: "not a uuid".to_owned(),
        }),
        Err(ConversionError::Invalid {
            field: "thread_id",
            ..
        })
    ));
    assert_eq!(
        MailMessage::try_from(proto::MailMessage {
            direction: 99,
            ..proto::MailMessage::from(message())
        })
        .unwrap_err(),
        ConversionError::Invalid {
            field: "direction",
            reason: "unknown value 99".to_owned(),
        }
    );
}

fn text() -> impl Strategy<Value = String> {
    "[a-z0-9@. ]{0,12}"
}

fn id() -> impl Strategy<Value = String> {
    "[a-z0-9-]{1,12}"
}

fn time() -> impl Strategy<Value = DateTime<Utc>> {
    (0i64..4_102_444_800, 0u32..1_000_000_000)
        .prop_map(|(seconds, nanos)| DateTime::from_timestamp(seconds, nanos).unwrap())
}

fn direction_value() -> impl Strategy<Value = MessageDirection> {
    proptest::sample::select(MessageDirection::iter().collect::<Vec<_>>())
}

fn risk() -> impl Strategy<Value = InjectionRisk> {
    proptest::sample::select(InjectionRisk::iter().collect::<Vec<_>>())
}

fn indexed_message() -> impl Strategy<Value = IndexedMessage> {
    (
        (
            id(),
            proptest::option::of(text()),
            direction_value(),
            text(),
        ),
        (
            proptest::collection::vec(text(), 0..3),
            proptest::collection::vec(text(), 0..3),
            text(),
            text(),
            proptest::option::of(text()),
        ),
        (
            time(),
            risk(),
            proptest::option::of(proptest::sample::select(
                SendState::iter().collect::<Vec<_>>(),
            )),
            proptest::option::of(time()),
        ),
    )
        .prop_map(
            |(
                (message_id, thread_id, direction, from),
                (to, cc, subject, preview, text_body),
                (at, injection_risk, send_state, send_at),
            )| IndexedMessage {
                message_id,
                thread_id,
                direction,
                from,
                to,
                cc,
                subject,
                preview,
                text_body,
                at,
                injection_risk,
                send_state,
                send_at,
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn any_index_page_round_trips(
        messages in proptest::collection::vec(indexed_message(), 0..4),
        next in proptest::option::of((time(), id())),
    ) {
        let page = IndexPage {
            messages,
            next: next.map(|(at, message_id)| IndexCursor { at, message_id }),
        };
        let wire = proto::ListIndexedResponse::from(page.clone());
        prop_assert_eq!(IndexPage::try_from(wire).unwrap(), page);
    }

    #[test]
    fn any_window_read_round_trips(
        sent in any::<bool>(),
        days in any::<u16>(),
        limit in any::<u16>(),
        texts in any::<u16>(),
        snippet_chars in any::<u16>(),
    ) {
        let agent = user("macro|ada@example.com");
        let read = RecentRead::Window(InboxWindow {
            folder: if sent { RecentMailFolder::Sent } else { RecentMailFolder::Inbox },
            days,
            limit,
            texts,
            snippet_chars,
        });
        prop_assert_eq!(
            recent_read(recent_messages_request(&agent, read)).unwrap(),
            (agent, read)
        );
    }
}

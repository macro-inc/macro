use super::*;
use crate::models::{Link, ResolvedSendingInbox, UserProvider};
use calendar_events_core::ics::CalendarEventForwardKind;
use calendar_events_core::ics::{CalendarEventForward, CalendarEventIcs};
use rootcause::Report;
use std::sync::Mutex;

const EVENT_ICS: &str = "BEGIN:VCALENDAR\r\nMETHOD:PUBLISH\r\nEND:VCALENDAR\r\n";

fn actor() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|guest@example.com").unwrap()
}

fn link(address: &str) -> Link {
    link_owned_by(Uuid::from_u128(0x11), actor(), address)
}

fn link_owned_by(id: Uuid, owner: MacroUserIdStr<'static>, address: &str) -> Link {
    Link {
        id,
        macro_id: owner,
        fusionauth_user_id: String::new(),
        email_address: EmailStr::try_from(address.to_owned()).unwrap(),
        provider: UserProvider::Gmail,
        is_sync_active: true,
        is_primary: false,
        created_at: Default::default(),
        updated_at: Default::default(),
    }
}

fn contact(email: &str) -> ContactInfo {
    ContactInfo {
        email: email.to_owned(),
        name: None,
        photo_url: None,
    }
}

/// One fake behind every port, recording what the use case asked of each.
#[derive(Default)]
struct Fake {
    /// What the calendar answers; `None` is an event the requester cannot forward.
    forward: Option<CalendarEventForward>,
    /// Inboxes the requester can send from.
    inboxes: Vec<&'static str>,
    resolved_addresses: Mutex<Vec<Option<String>>>,
    /// The invitees each calendar read was asked to name.
    invitees: Mutex<Vec<Vec<IcsParticipant>>>,
    sent: Mutex<Vec<(Uuid, CreateDraftInput, Vec<SourcedAttachment>)>>,
}

impl CalendarEventForwardSource for Fake {
    async fn event_forward(
        &self,
        requester_id: &str,
        _event_id: Uuid,
        invitees: &[IcsParticipant],
    ) -> Result<Option<CalendarEventForward>, Report> {
        assert_eq!(requester_id, "macro|guest@example.com");
        self.invitees.lock().unwrap().push(invitees.to_vec());
        Ok(self.forward.clone())
    }
}

impl SendingInboxResolver for Fake {
    async fn resolve_sending_inbox(
        &self,
        _macro_id: MacroUserIdStr<'_>,
        request: SendingInboxRequest<'_>,
    ) -> Result<ResolvedSendingInbox, EmailErr> {
        let requested = request.requested_address.map(str::to_owned);
        self.resolved_addresses
            .lock()
            .unwrap()
            .push(requested.clone());
        let requested = requested.unwrap_or_default();
        if !self.inboxes.contains(&requested.as_str()) {
            return Err(EmailErr::UnknownSendingInbox {
                requested,
                available: self.inboxes.iter().map(|inbox| inbox.to_string()).collect(),
            });
        }
        Ok(ResolvedSendingInbox {
            link: link(&requested),
            sender_address: None,
            accessible_inboxes: self.inboxes.iter().map(|inbox| link(inbox)).collect(),
        })
    }
}

impl EmailFileSendService for Fake {
    async fn send_message_with_files(
        &self,
        link: &Link,
        _accessible_inboxes: &[Link],
        input: CreateDraftInput,
        files: Vec<SourcedAttachment>,
    ) -> Result<CreatedDraft, EmailErr> {
        let created = CreatedDraft {
            draft_generation: 0,
            db_id: Uuid::from_u128(0xd1),
            provider_id: None,
            replying_to_id: None,
            provider_thread_id: None,
            thread_db_id: Uuid::from_u128(0x7a),
            link_id: link.id,
            subject: input.subject.clone(),
            to: input.to.clone(),
            cc: input.cc.clone(),
            bcc: Vec::new(),
            body_text: input.body_text.clone(),
            body_html: None,
            body_macro: None,
            headers_json: None,
            send_time: None,
        };
        self.sent.lock().unwrap().push((link.id, input, files));
        Ok(created)
    }
}

fn guest_copy(title: &str) -> Fake {
    Fake {
        forward: Some(CalendarEventForward {
            ics: CalendarEventIcs {
                title: title.to_owned(),
                document: EVENT_ICS.to_owned(),
            },
            inbox: "guest@example.com".to_owned(),
            kind: CalendarEventForwardKind::EventFile,
        }),
        inboxes: vec!["work@example.com", "guest@example.com"],
        ..Fake::default()
    }
}

const INVITATION_ICS: &str = "BEGIN:VCALENDAR\r\nMETHOD:REQUEST\r\nEND:VCALENDAR\r\n";

/// A guest's copy of an invitation from an organizer outside Google.
fn outside_invitation() -> Fake {
    Fake {
        forward: Some(CalendarEventForward {
            ics: CalendarEventIcs {
                title: "Board review".to_owned(),
                document: INVITATION_ICS.to_owned(),
            },
            inbox: "guest@example.com".to_owned(),
            kind: CalendarEventForwardKind::Invitation {
                organizer: IcsParticipant {
                    email: "organizer@exchange.example".to_owned(),
                    name: Some("The Organizer".to_owned()),
                },
            },
        }),
        ..guest_copy("Board review")
    }
}

async fn forward(
    fake: &Fake,
    request: EventForwardRequest,
) -> Result<CreatedDraft, EventForwardError> {
    forward_event(fake, fake, fake, actor(), Uuid::from_u128(0xe1), request).await
}

#[tokio::test]
async fn sends_the_event_file_from_the_inbox_holding_the_copy() {
    let fake = guest_copy("Office tour");
    let sent = forward(
        &fake,
        EventForwardRequest {
            to: vec![contact("friend@example.org")],
            body_text: Some("Office tour\nWhen: Friday".to_owned()),
        },
    )
    .await
    .unwrap();

    assert_eq!(sent.db_id, Uuid::from_u128(0xd1));
    assert_eq!(
        *fake.resolved_addresses.lock().unwrap(),
        [Some("guest@example.com".to_owned())],
        "the copy's own inbox sends, not the requester's default one"
    );
    let sent = fake.sent.lock().unwrap();
    let (_, input, files) = &sent[0];
    assert_eq!(input.subject, "Office tour");
    assert_eq!(input.to.len(), 1);
    assert_eq!(input.to[0].email, "friend@example.org");
    assert!(input.cc.is_empty() && input.bcc.is_empty());
    assert_eq!(input.replying_to_id, None);
    let body = input.body_text.as_deref().unwrap();
    assert!(body.starts_with("Office tour\nWhen: Friday\n\n"), "{body}");
    assert!(
        body.ends_with("You won't be on the organizer's guest list."),
        "{body}"
    );
    let html = URL_SAFE_NO_PAD
        .decode(input.body_html.as_deref().unwrap())
        .unwrap();
    let html = String::from_utf8(html).unwrap();
    assert!(
        html.starts_with("<div>Office tour<br>When: Friday<br><br>This invitation"),
        "{html}"
    );
    assert_eq!(
        input.actor.as_ref().map(ToString::to_string).as_deref(),
        Some("macro|guest@example.com")
    );
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].file_name, "Office tour.ics");
    assert_eq!(files[0].content_type, "text/calendar");
    assert_eq!(files[0].bytes, EVENT_ICS.as_bytes());
    assert!(!files[0].is_inline);
}

#[tokio::test]
async fn an_outside_organizers_invitation_goes_out_answerable_to_the_recipients_and_organizer() {
    let fake = outside_invitation();
    forward(
        &fake,
        EventForwardRequest {
            to: vec![ContactInfo {
                name: Some("A Friend".to_owned()),
                ..contact(" friend@example.org ")
            }],
            body_text: Some("Board review\nWhen: Friday".to_owned()),
        },
    )
    .await
    .unwrap();

    assert_eq!(
        *fake.invitees.lock().unwrap(),
        [vec![IcsParticipant {
            email: "friend@example.org".to_owned(),
            name: Some("A Friend".to_owned()),
        }]],
        "the calendar names exactly the validated recipients"
    );
    let sent = fake.sent.lock().unwrap();
    let (_, input, files) = &sent[0];
    let to: Vec<_> = input
        .to
        .iter()
        .map(|to| (to.email.as_str(), to.name.as_deref()))
        .collect();
    assert_eq!(
        to,
        [
            ("friend@example.org", Some("A Friend")),
            ("organizer@exchange.example", Some("The Organizer")),
        ],
        "the organizer is addressed beside the recipients, as Google does"
    );
    assert!(input.cc.is_empty() && input.bcc.is_empty());
    let body = input.body_text.as_deref().unwrap();
    assert!(body.starts_with("Board review\nWhen: Friday\n\n"), "{body}");
    assert!(
        body.ends_with("Your answer goes to the organizer."),
        "{body}"
    );
    assert!(
        !body.contains("attached file") && !body.contains("copied"),
        "{body}"
    );
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].content_type, "text/calendar; method=REQUEST");
    assert!(
        files[0].is_inline,
        "the invitation is the message's calendar body"
    );
    assert_eq!(files[0].bytes, INVITATION_ICS.as_bytes());
    assert_eq!(files[1].file_name, "invite.ics");
    assert_eq!(files[1].content_type, "application/ics");
    assert!(!files[1].is_inline);
    assert_eq!(files[1].bytes, INVITATION_ICS.as_bytes());
}

#[tokio::test]
async fn an_organizer_among_the_recipients_is_not_addressed_twice() {
    let fake = outside_invitation();
    forward(
        &fake,
        EventForwardRequest {
            to: vec![contact("Organizer@Exchange.example")],
            body_text: None,
        },
    )
    .await
    .unwrap();

    let sent = fake.sent.lock().unwrap();
    let to: Vec<_> = sent[0].1.to.iter().map(|to| to.email.as_str()).collect();
    assert_eq!(to, ["Organizer@Exchange.example"]);
    assert!(sent[0].1.cc.is_empty());
}

#[tokio::test]
async fn a_missing_body_names_the_event_and_says_the_guest_list_is_unchanged() {
    let fake = guest_copy("  ");
    forward(
        &fake,
        EventForwardRequest {
            to: vec![contact("friend@example.org")],
            body_text: Some("   ".to_owned()),
        },
    )
    .await
    .unwrap();

    let sent = fake.sent.lock().unwrap();
    let (_, input, files) = &sent[0];
    assert_eq!(input.subject, "Untitled event");
    let body = input.body_text.as_deref().unwrap();
    assert!(body.starts_with("Untitled event\n\n"), "{body}");
    assert!(
        body.contains("You won't be on the organizer's guest list."),
        "{body}"
    );
    assert_eq!(files[0].file_name, "Untitled event.ics");
}

#[tokio::test]
async fn markup_in_the_body_is_escaped_and_the_title_cannot_name_a_path() {
    let fake = guest_copy("Q3/Q4 <review>");
    forward(
        &fake,
        EventForwardRequest {
            to: vec![contact("friend@example.org")],
            body_text: Some("<b>&</b>".to_owned()),
        },
    )
    .await
    .unwrap();

    let sent = fake.sent.lock().unwrap();
    let (_, input, files) = &sent[0];
    let html = URL_SAFE_NO_PAD
        .decode(input.body_html.as_deref().unwrap())
        .unwrap();
    let html = String::from_utf8(html).unwrap();
    assert!(
        html.starts_with("<div>&lt;b&gt;&amp;&lt;/b&gt;<br><br>"),
        "{html}"
    );
    assert_eq!(files[0].file_name, "Q3-Q4 <review>.ics");
}

#[tokio::test]
async fn recipients_are_trimmed_and_deduplicated_in_order() {
    let fake = guest_copy("Office tour");
    forward(
        &fake,
        EventForwardRequest {
            to: vec![
                contact(" friend@example.org "),
                contact("other@example.org"),
                contact("Friend@Example.org"),
            ],
            body_text: None,
        },
    )
    .await
    .unwrap();

    let sent = fake.sent.lock().unwrap();
    let emails: Vec<_> = sent[0].1.to.iter().map(|to| to.email.as_str()).collect();
    assert_eq!(emails, ["friend@example.org", "other@example.org"]);
}

#[tokio::test]
async fn invalid_recipients_are_refused_before_anything_is_read() {
    for to in [
        vec![],
        vec![contact("not an address")],
        (0..=MAX_FORWARD_RECIPIENTS)
            .map(|index| contact(&format!("person{index}@example.org")))
            .collect(),
    ] {
        let fake = guest_copy("Office tour");
        let error = forward(
            &fake,
            EventForwardRequest {
                to,
                body_text: None,
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(error, EventForwardError::InvalidRecipients(_)),
            "{error:?}"
        );
        assert!(fake.resolved_addresses.lock().unwrap().is_empty());
        assert!(fake.sent.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn an_event_the_requester_cannot_forward_is_not_found() {
    let fake = Fake {
        inboxes: vec!["guest@example.com"],
        ..Fake::default()
    };
    let error = forward(
        &fake,
        EventForwardRequest {
            to: vec![contact("friend@example.org")],
            body_text: None,
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(error, EventForwardError::NotFound), "{error:?}");
    assert!(fake.sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_inbox_that_cannot_send_is_refused_rather_than_replaced() {
    let fake = Fake {
        inboxes: vec!["work@example.com"],
        ..guest_copy("Office tour")
    };
    let error = forward(
        &fake,
        EventForwardRequest {
            to: vec![contact("friend@example.org")],
            body_text: None,
        },
    )
    .await
    .unwrap_err();
    assert!(
        matches!(error, EventForwardError::InboxUnavailable),
        "{error:?}"
    );
    assert!(fake.sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn forwards_from_a_linked_accounts_copy_when_primary_is_not_a_guest() {
    struct LinkedFake {
        primary_link: Link,
        linked_link: Link,
        allow_linked: bool,
        sent: Mutex<Vec<(Uuid, CreateDraftInput)>>,
    }

    impl CalendarEventForwardSource for LinkedFake {
        async fn event_forward(
            &self,
            requester_id: &str,
            _event_id: Uuid,
            _invitees: &[IcsParticipant],
        ) -> Result<Option<CalendarEventForward>, Report> {
            if !self.allow_linked || requester_id != "macro|primary@example.com" {
                return Ok(None);
            }
            Ok(Some(CalendarEventForward {
                ics: CalendarEventIcs {
                    title: "Linked invite".to_owned(),
                    document: EVENT_ICS.to_owned(),
                },
                inbox: "linked@example.com".to_owned(),
                kind: CalendarEventForwardKind::EventFile,
            }))
        }
    }

    impl SendingInboxResolver for LinkedFake {
        async fn resolve_sending_inbox(
            &self,
            macro_id: MacroUserIdStr<'_>,
            request: SendingInboxRequest<'_>,
        ) -> Result<ResolvedSendingInbox, EmailErr> {
            assert_eq!(macro_id.as_ref(), "macro|primary@example.com");
            let accessible = if self.allow_linked {
                vec![self.primary_link.clone(), self.linked_link.clone()]
            } else {
                vec![self.primary_link.clone()]
            };
            let requested = request.requested_address.unwrap_or_default();
            let chosen = accessible
                .iter()
                .find(|inbox| {
                    inbox
                        .email_address
                        .0
                        .as_ref()
                        .eq_ignore_ascii_case(requested)
                })
                .cloned()
                .ok_or_else(|| EmailErr::UnknownSendingInbox {
                    requested: requested.to_owned(),
                    available: accessible
                        .iter()
                        .map(|inbox| inbox.email_address.0.as_ref().to_owned())
                        .collect(),
                })?;
            Ok(ResolvedSendingInbox {
                link: chosen,
                sender_address: None,
                accessible_inboxes: accessible,
            })
        }
    }

    impl EmailFileSendService for LinkedFake {
        async fn send_message_with_files(
            &self,
            link: &Link,
            _accessible_inboxes: &[Link],
            input: CreateDraftInput,
            _files: Vec<SourcedAttachment>,
        ) -> Result<CreatedDraft, EmailErr> {
            let created = CreatedDraft {
                draft_generation: 0,
                db_id: Uuid::from_u128(0xd2),
                provider_id: None,
                replying_to_id: None,
                provider_thread_id: None,
                thread_db_id: Uuid::from_u128(0x7b),
                link_id: link.id,
                subject: input.subject.clone(),
                to: input.to.clone(),
                cc: Vec::new(),
                bcc: Vec::new(),
                body_text: input.body_text.clone(),
                body_html: None,
                body_macro: None,
                headers_json: None,
                send_time: None,
            };
            self.sent.lock().unwrap().push((link.id, input));
            Ok(created)
        }
    }

    let primary = MacroUserIdStr::parse_from_str("macro|primary@example.com").unwrap();
    let child = MacroUserIdStr::parse_from_str("macro|linked-child@example.com").unwrap();
    let linked_link_id = Uuid::from_u128(0x22);
    let fake = LinkedFake {
        primary_link: link_owned_by(
            Uuid::from_u128(0x11),
            primary.clone(),
            "primary@example.com",
        ),
        linked_link: link_owned_by(linked_link_id, child, "linked@example.com"),
        allow_linked: true,
        sent: Mutex::new(Vec::new()),
    };

    let created = forward_event(
        &fake,
        &fake,
        &fake,
        primary.clone(),
        Uuid::from_u128(0xe2),
        EventForwardRequest {
            to: vec![contact("friend@example.org")],
            body_text: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(created.link_id, linked_link_id);
    {
        let sent = fake.sent.lock().unwrap();
        assert_eq!(sent[0].0, linked_link_id);
        assert_eq!(
            sent[0].1.actor.as_ref().map(ToString::to_string).as_deref(),
            Some("macro|primary@example.com")
        );
    }

    let unlinked = LinkedFake {
        allow_linked: false,
        ..fake
    };
    let refused = forward_event(
        &unlinked,
        &unlinked,
        &unlinked,
        primary,
        Uuid::from_u128(0xe2),
        EventForwardRequest {
            to: vec![contact("friend@example.org")],
            body_text: None,
        },
    )
    .await
    .unwrap_err();
    assert!(
        matches!(refused, EventForwardError::NotFound),
        "{refused:?}"
    );
}

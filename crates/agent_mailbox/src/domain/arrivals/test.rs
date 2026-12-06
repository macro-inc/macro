use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use chrono::DateTime;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;

use super::*;
use crate::domain::expectations::{ExpectedDomain, MailExpectation};
use crate::domain::models::{
    AgentMailbox, CreateMailbox, MessageList, MessagePage, OutgoingMessage, ProviderMailboxId,
    ProviderMessageId, ProvisionedMailbox, ReplyMessage, SentMessage,
};

const ADA: &str = "macro|ada@agents.macro.invalid";
const ADA_INBOX: &str = "inbox-ada";

fn ada() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(ADA).unwrap().into_owned()
}

/// Messages the provider holds, by id; only reads are used here.
#[derive(Default)]
struct FakeProvider {
    messages: Mutex<HashMap<String, MailMessage>>,
    unavailable: Mutex<bool>,
    /// Every mailbox a read went to.
    reads: Mutex<Vec<ProviderMailboxId>>,
}

impl MailProvider for FakeProvider {
    async fn create_mailbox(&self, _: &CreateMailbox) -> Result<ProvisionedMailbox, ProviderError> {
        unimplemented!("arrivals never create")
    }

    async fn limit_sends_per_hour(
        &self,
        _: &ProviderMailboxId,
        _: u32,
    ) -> Result<(), ProviderError> {
        unimplemented!("arrivals never cap")
    }

    async fn delete_mailbox(&self, _: &ProviderMailboxId) -> Result<(), ProviderError> {
        unimplemented!("arrivals never delete")
    }

    async fn list_messages(
        &self,
        _: &ProviderMailboxId,
        _: &MessagePage,
    ) -> Result<MessageList, ProviderError> {
        unimplemented!("arrivals never list")
    }

    async fn read_message(
        &self,
        mailbox: &ProviderMailboxId,
        message: &ProviderMessageId,
    ) -> Result<MailMessage, ProviderError> {
        self.reads.lock().unwrap().push(mailbox.clone());
        if *self.unavailable.lock().unwrap() {
            return Err(ProviderError::Unavailable);
        }
        self.messages
            .lock()
            .unwrap()
            .get(&message.0)
            .cloned()
            .ok_or(ProviderError::NotFound)
    }

    async fn send(
        &self,
        _: &ProviderMailboxId,
        _: &OutgoingMessage,
        _: Uuid,
    ) -> Result<SentMessage, ProviderError> {
        unimplemented!("arrivals never send")
    }

    async fn reply(
        &self,
        _: &ProviderMailboxId,
        _: &ProviderMessageId,
        _: &ReplyMessage,
        _: Uuid,
    ) -> Result<SentMessage, ProviderError> {
        unimplemented!("arrivals never reply")
    }
}

/// The outbox in memory: recorded mail by (mailbox, message), and which
/// were relayed or deferred.
#[derive(Default)]
struct FakeOutbox {
    /// Every expectation held, open or closed: the domain decides which.
    expectations: Mutex<Vec<MailExpectation>>,
    recorded: Mutex<Vec<ReceivedMail>>,
    relayed: Mutex<Vec<String>>,
    deferred: Mutex<Vec<String>>,
}

impl ArrivalOutbox for FakeOutbox {
    type Err = std::convert::Infallible;

    async fn mailbox_by_provider(
        &self,
        mailbox: &ProviderMailboxId,
    ) -> Result<Option<AgentMailbox>, Self::Err> {
        Ok((mailbox.0 == ADA_INBOX).then(|| AgentMailbox {
            agent: ada(),
            create_key: Uuid::from_u128(1),
            provider: Some(ProvisionedMailbox {
                id: ProviderMailboxId(ADA_INBOX.to_owned()),
                address: "ada@example.net".to_owned(),
            }),
            ready: true,
        }))
    }

    async fn open_expectations(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Vec<MailExpectation>, Self::Err> {
        Ok(self.expectations.lock().unwrap().clone())
    }

    async fn record_received(
        &self,
        mail: &ReceivedMail,
        _: &crate::domain::models::IndexedMessage,
    ) -> Result<bool, Self::Err> {
        let mut recorded = self.recorded.lock().unwrap();
        if recorded
            .iter()
            .any(|seen| seen.mailbox == mail.mailbox && seen.message == mail.message)
        {
            return Ok(false);
        }
        recorded.push(mail.clone());
        Ok(true)
    }

    async fn claim_due(&self, _: u16, _: Duration) -> Result<Vec<ReceivedMail>, Self::Err> {
        let relayed = self.relayed.lock().unwrap().clone();
        Ok(self
            .recorded
            .lock()
            .unwrap()
            .iter()
            .filter(|mail| mail.disposition != Disposition::Automated)
            .filter(|mail| !relayed.contains(&mail.message.0))
            .cloned()
            .collect())
    }

    async fn mark_published(&self, mail: &ReceivedMail) -> Result<(), Self::Err> {
        for recorded in self.recorded.lock().unwrap().iter_mut() {
            if recorded.message == mail.message {
                recorded.published = true;
            }
        }
        Ok(())
    }

    async fn mark_relayed(&self, mail: &ReceivedMail) -> Result<(), Self::Err> {
        self.relayed.lock().unwrap().push(mail.message.0.clone());
        Ok(())
    }

    async fn defer(&self, mail: &ReceivedMail) -> Result<(), Self::Err> {
        self.deferred.lock().unwrap().push(mail.message.0.clone());
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
#[error("down")]
struct Down;

/// Published events and wakes, in order; either can be made to fail. Change
/// hints are kept apart.
#[derive(Default)]
struct Calls {
    log: Mutex<Vec<String>>,
    changes: Mutex<Vec<String>>,
    fail_publish: Mutex<bool>,
    fail_wake: Mutex<bool>,
}

struct FakeEvents(std::sync::Arc<Calls>);

impl MailEvents for FakeEvents {
    type Err = Down;

    async fn received(&self, mail: &ReceivedMail) -> Result<(), Self::Err> {
        if *self.0.fail_publish.lock().unwrap() {
            return Err(Down);
        }
        self.0
            .log
            .lock()
            .unwrap()
            .push(format!("event {} {}", mail.agent, mail.message.0));
        Ok(())
    }
}

struct FakeWakes(std::sync::Arc<Calls>);

impl AgentWakes for FakeWakes {
    type Err = Down;

    async fn wake(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        if *self.0.fail_wake.lock().unwrap() {
            return Err(Down);
        }
        self.0.log.lock().unwrap().push(format!("wake {agent}"));
        Ok(())
    }
}

struct FakeChanges(std::sync::Arc<Calls>);

impl MailChanges for FakeChanges {
    fn changed(&self, agent: &MacroUserIdStr<'_>, messages: &[ProviderMessageId]) {
        for message in messages {
            self.0
                .changes
                .lock()
                .unwrap()
                .push(format!("{agent} {}", message.0));
        }
    }
}

type Arrivals = MailArrivals<FakeOutbox, FakeProvider, FakeEvents, FakeWakes, FakeChanges>;

fn arrivals() -> (Arrivals, std::sync::Arc<Calls>) {
    let calls = std::sync::Arc::new(Calls::default());
    (
        MailArrivals::new(
            FakeOutbox::default(),
            FakeProvider::default(),
            FakeEvents(calls.clone()),
            FakeWakes(calls.clone()),
            FakeChanges(calls.clone()),
        ),
        calls,
    )
}

fn inbound(id: &str, from: &str) -> MailMessage {
    MailMessage {
        id: ProviderMessageId(id.to_owned()),
        mailbox: ProviderMailboxId(ADA_INBOX.to_owned()),
        thread_id: None,
        direction: MessageDirection::Inbound,
        from: from.to_owned(),
        to: vec!["ada@example.net".to_owned()],
        cc: vec![],
        subject: "Hello".to_owned(),
        text_body: Some("Hi Ada".to_owned()),
        html_body: None,
        created_at: Some("2026-12-01T10:00:00Z".parse().unwrap()),
        injection_risk: InjectionRisk::None,
        headers: BTreeMap::new(),
        attachment_count: 0,
    }
}

fn notice(id: &str) -> MailNotice {
    MailNotice {
        mailbox: ProviderMailboxId(ADA_INBOX.to_owned()),
        message: ProviderMessageId(id.to_owned()),
    }
}

fn hold(arrivals: &Arrivals, message: MailMessage) {
    arrivals
        .provider
        .messages
        .lock()
        .unwrap()
        .insert(message.id.0.clone(), message);
}

#[tokio::test]
async fn mail_from_a_person_is_recorded_once_then_published_and_woken() {
    let (arrivals, calls) = arrivals();
    hold(&arrivals, inbound("msg-1", "person@example.com"));

    let first = arrivals.mail_arrived(notice("msg-1"), None).await.unwrap();
    let again = arrivals.mail_arrived(notice("msg-1"), None).await.unwrap();
    let relayed = arrivals.relay().await.unwrap();
    let relayed_again = arrivals.relay().await.unwrap();

    assert_eq!(first, Arrival::Recorded(Disposition::Wake));
    assert_eq!(again, Arrival::Duplicate);
    assert_eq!((relayed, relayed_again), (1, 0));
    assert_eq!(
        *calls.log.lock().unwrap(),
        vec![format!("event {ADA} msg-1"), format!("wake {ADA}")]
    );
    assert_eq!(
        *calls.changes.lock().unwrap(),
        vec![format!("{ADA} msg-1")],
        "recording it is a hint; the repeat and the relay are not"
    );
    let recorded = arrivals.outbox.recorded.lock().unwrap();
    assert_eq!(
        recorded[0].received_at,
        "2026-12-01T10:00:00Z".parse::<DateTime<Utc>>().unwrap()
    );
}

#[tokio::test]
async fn automated_mail_is_recorded_without_a_wake_and_high_risk_mail_reaches_the_agent_to_tell_its_owner()
 {
    let (arrivals, calls) = arrivals();
    let mut auto_reply = inbound("auto", "person@example.com");
    auto_reply
        .headers
        .insert("auto-submitted".to_owned(), "auto-replied".to_owned());
    let mut newsletter = inbound("news", "news@example.com");
    newsletter.headers.insert(
        "list-unsubscribe".to_owned(),
        "<mailto:x@example.com>".to_owned(),
    );
    let mut bulk = inbound("bulk", "deals@example.com");
    bulk.headers
        .insert("precedence".to_owned(), "Bulk".to_owned());
    let no_reply = inbound("noreply", "No_Reply+bounce-17@example.com");
    let mut risky = inbound("risky", "person@example.com");
    risky.injection_risk = InjectionRisk::High;
    let mut answered = inbound("human", "person@example.com");
    answered
        .headers
        .insert("auto-submitted".to_owned(), "no".to_owned());
    for message in [auto_reply, newsletter, bulk, no_reply, risky, answered] {
        hold(&arrivals, message);
    }

    let mut dispositions = Vec::new();
    for id in ["auto", "news", "bulk", "noreply", "risky", "human"] {
        dispositions.push(arrivals.mail_arrived(notice(id), None).await.unwrap());
    }
    arrivals.relay().await.unwrap();

    assert_eq!(
        dispositions,
        vec![
            Arrival::Recorded(Disposition::Automated),
            Arrival::Recorded(Disposition::Automated),
            Arrival::Recorded(Disposition::Automated),
            Arrival::Recorded(Disposition::Automated),
            Arrival::Recorded(Disposition::HighRisk),
            Arrival::Recorded(Disposition::Wake),
        ]
    );
    assert_eq!(
        *calls.log.lock().unwrap(),
        vec![
            format!("event {ADA} risky"),
            format!("wake {ADA}"),
            format!("event {ADA} human"),
            format!("wake {ADA}"),
        ],
        "automated mail never reaches the agent; high-risk mail does, for its owner"
    );
    assert_eq!(
        *calls.changes.lock().unwrap(),
        vec![
            format!("{ADA} auto"),
            format!("{ADA} news"),
            format!("{ADA} bulk"),
            format!("{ADA} noreply"),
            format!("{ADA} risky"),
            format!("{ADA} human"),
        ],
        "every recorded message is in the index, so its admins hear of each"
    );
}

#[tokio::test]
async fn a_delivery_for_nothing_real_wakes_nobody() {
    let (arrivals, calls) = arrivals();
    let mut sent = inbound("sent", "ada@example.net");
    sent.direction = MessageDirection::Outbound;
    let mut elsewhere = inbound("elsewhere", "person@example.com");
    elsewhere.mailbox = ProviderMailboxId("inbox-ben".to_owned());
    hold(&arrivals, sent);
    hold(&arrivals, elsewhere);
    let unknown_mailbox = MailNotice {
        mailbox: ProviderMailboxId("inbox-nobody".to_owned()),
        message: ProviderMessageId("msg-1".to_owned()),
    };

    let outcomes = [
        arrivals.mail_arrived(unknown_mailbox, None).await.unwrap(),
        arrivals.mail_arrived(notice("sent"), None).await.unwrap(),
        arrivals
            .mail_arrived(notice("elsewhere"), None)
            .await
            .unwrap(),
    ];
    arrivals.relay().await.unwrap();

    assert_eq!(
        outcomes,
        [Arrival::UnknownMailbox, Arrival::Ignored, Arrival::Ignored,]
    );
    assert!(arrivals.outbox.recorded.lock().unwrap().is_empty());
    assert!(calls.log.lock().unwrap().is_empty());
    assert!(
        !arrivals
            .provider
            .reads
            .lock()
            .unwrap()
            .contains(&ProviderMailboxId("inbox-nobody".to_owned())),
        "a mailbox this environment does not have is never read"
    );
}

#[tokio::test]
async fn a_message_the_provider_cannot_serve_yet_is_left_for_the_redelivery() {
    let (arrivals, _) = arrivals();

    let missing = arrivals.mail_arrived(notice("not-yet"), None).await;

    assert!(matches!(missing, Err(AgentMailboxError::Unavailable)));
    assert!(arrivals.outbox.recorded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_provider_that_cannot_be_read_records_nothing_so_the_delivery_comes_again() {
    let (arrivals, _) = arrivals();
    hold(&arrivals, inbound("msg-1", "person@example.com"));
    *arrivals.provider.unavailable.lock().unwrap() = true;

    let refused = arrivals.mail_arrived(notice("msg-1"), None).await;

    assert!(matches!(refused, Err(AgentMailboxError::Unavailable)));
    assert!(arrivals.outbox.recorded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_failed_publish_or_wake_is_deferred_and_a_retry_publishes_once() {
    let (arrivals, calls) = arrivals();
    hold(&arrivals, inbound("msg-1", "person@example.com"));
    arrivals.mail_arrived(notice("msg-1"), None).await.unwrap();

    *calls.fail_publish.lock().unwrap() = true;
    let publish_failed = arrivals.relay().await.unwrap();
    *calls.fail_publish.lock().unwrap() = false;
    *calls.fail_wake.lock().unwrap() = true;
    let wake_failed = arrivals.relay().await.unwrap();
    *calls.fail_wake.lock().unwrap() = false;
    let relayed = arrivals.relay().await.unwrap();

    assert_eq!((publish_failed, wake_failed, relayed), (0, 0, 1));
    assert_eq!(
        *arrivals.outbox.deferred.lock().unwrap(),
        vec!["msg-1", "msg-1"]
    );
    assert_eq!(
        *calls.log.lock().unwrap(),
        vec![format!("event {ADA} msg-1"), format!("wake {ADA}")],
        "a failed wake retries only the wake"
    );
}

/// A site's verification mail as it arrives: from a no-reply sender on a
/// subdomain, with only an HTML part.
fn verification_mail(id: &str) -> MailMessage {
    let mut mail = inbound(id, "noreply@tm.example.com");
    mail.subject = "Your temporary verification code is 482913".to_owned();
    mail.text_body = Some(String::new());
    mail.html_body = Some(include_str!("verification.html").to_owned());
    mail
}

fn expect(arrivals: &Arrivals, domain: &str, until: DateTime<Utc>) {
    arrivals
        .outbox
        .expectations
        .lock()
        .unwrap()
        .push(MailExpectation {
            from_domain: ExpectedDomain::parse(domain).unwrap(),
            until,
        });
}

#[tokio::test]
async fn expected_verification_mail_from_a_no_reply_sender_wakes_the_agent_once() {
    let (arrivals, calls) = arrivals();
    expect(&arrivals, "example.com", Utc::now() + Duration::minutes(30));
    hold(&arrivals, verification_mail("code"));
    hold(&arrivals, inbound("person", "person@example.com"));

    let first = arrivals.mail_arrived(notice("code"), None).await.unwrap();
    let again = arrivals.mail_arrived(notice("code"), None).await.unwrap();
    let person = arrivals.mail_arrived(notice("person"), None).await.unwrap();
    arrivals.relay().await.unwrap();
    arrivals.relay().await.unwrap();

    assert_eq!(first, Arrival::Recorded(Disposition::Wake));
    assert_eq!(again, Arrival::Duplicate);
    assert_eq!(person, Arrival::Recorded(Disposition::Wake));
    assert_eq!(
        *calls.log.lock().unwrap(),
        vec![
            format!("event {ADA} code"),
            format!("wake {ADA}"),
            format!("event {ADA} person"),
            format!("wake {ADA}"),
        ],
        "published and woken once each"
    );
    assert_eq!(
        arrivals
            .outbox
            .recorded
            .lock()
            .unwrap()
            .iter()
            .map(|mail| mail
                .expected_from_domain
                .as_ref()
                .map(ExpectedDomain::as_str))
            .collect::<Vec<_>>(),
        vec![Some("example.com"), None],
        "only mail the expectation let through names it; a person's wakes anyway"
    );
}

#[tokio::test]
async fn verification_mail_nobody_expects_now_stays_automated() {
    let (unexpected, unexpected_calls) = arrivals();
    hold(&unexpected, verification_mail("code"));
    expect(
        &unexpected,
        "other.example.org",
        Utc::now() + Duration::minutes(30),
    );
    let (expired, expired_calls) = arrivals();
    hold(&expired, verification_mail("code"));
    expect(&expired, "example.com", Utc::now() - Duration::minutes(1));

    let unexpected_arrival = unexpected.mail_arrived(notice("code"), None).await.unwrap();
    let expired_arrival = expired.mail_arrived(notice("code"), None).await.unwrap();
    unexpected.relay().await.unwrap();
    expired.relay().await.unwrap();

    assert_eq!(
        unexpected_arrival,
        Arrival::Recorded(Disposition::Automated)
    );
    assert_eq!(expired_arrival, Arrival::Recorded(Disposition::Automated));
    assert!(unexpected_calls.log.lock().unwrap().is_empty());
    assert!(expired_calls.log.lock().unwrap().is_empty());
}

#[tokio::test]
async fn expected_mail_rated_high_risk_stays_high_risk() {
    let (arrivals, _) = arrivals();
    expect(&arrivals, "example.com", Utc::now() + Duration::minutes(30));
    let mut risky = verification_mail("risky");
    risky.injection_risk = InjectionRisk::High;
    hold(&arrivals, risky);

    let arrival = arrivals.mail_arrived(notice("risky"), None).await.unwrap();

    assert_eq!(arrival, Arrival::Recorded(Disposition::HighRisk));
}

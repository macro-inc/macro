use chrono::{DateTime, Duration, TimeZone, Utc};
use macro_uuid::Uuid;

use super::*;

const OWNER: &str = "me@acme.test";

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 6, 30, 12, 0, 0)
        .single()
        .unwrap_or_default()
}

fn days_ago(days: i64) -> DateTime<Utc> {
    now() - Duration::days(days)
}

fn received(
    thread: &str,
    from: &str,
    name: Option<&str>,
    labels: &[&str],
    days: i64,
) -> MailboxMessage {
    MailboxMessage {
        inbox: OWNER.to_owned(),
        thread: Some(thread.to_owned()),
        macro_thread: Some(Uuid::now_v7()),
        from: Some(Sender {
            name: name.map(str::to_owned),
            address: from.to_owned(),
        }),
        to: vec![OWNER.to_owned()],
        subject: Some(format!("About {thread}")),
        labels: labels.iter().map(|label| (*label).to_owned()).collect(),
        at: Some(days_ago(days)),
    }
}

fn sent(thread: &str, to: &str, subject: &str, days: i64) -> MailboxMessage {
    MailboxMessage {
        inbox: OWNER.to_owned(),
        thread: Some(thread.to_owned()),
        macro_thread: None,
        from: Some(Sender {
            name: None,
            address: OWNER.to_owned(),
        }),
        to: vec![to.to_owned()],
        subject: Some(subject.to_owned()),
        labels: vec![labels::SENT.to_owned()],
        at: Some(days_ago(days)),
    }
}

/// `name` at the first free mail provider.
fn free_mail(name: &str) -> String {
    format!("{name}@{}", PUBLIC_DOMAINS[0])
}

fn only(month: &Month) -> &Observed {
    assert_eq!(month.observed.len(), 1, "{:?}", month.observed);
    &month.observed[0]
}

fn acts(list: &[Act]) -> BTreeSet<Act> {
    list.iter().cloned().collect()
}

#[test]
fn a_labeled_message_left_in_the_inbox_is_only_labeled() {
    let month = observe(
        &[received(
            "t1",
            "a@vendor.test",
            None,
            &[
                "INBOX",
                "UNREAD",
                "Receipts",
                "CATEGORY_UPDATES",
                "Label_12",
            ],
            3,
        )],
        &[],
        now(),
    );
    assert_eq!(
        only(&month).acts,
        acts(&[Act::Label("Receipts".to_owned())])
    );
}

#[test]
fn a_message_out_of_the_inbox_and_untouched_is_archived() {
    let month = observe(
        &[received("t1", "a@vendor.test", None, &["Receipts"], 3)],
        &[],
        now(),
    );
    assert_eq!(
        only(&month).acts,
        acts(&[Act::Label("Receipts".to_owned()), Act::Archive])
    );
}

#[test]
fn mail_out_of_the_inbox_whose_macro_thread_is_unknown_is_not_archived() {
    let mut message = received("t1", "a@vendor.test", None, &["Receipts"], 3);
    message.macro_thread = None;
    let month = observe(&[message], &[], now());
    assert_eq!(
        only(&month).acts,
        acts(&[Act::Label("Receipts".to_owned())])
    );
}

#[test]
fn one_forward_answers_only_the_newest_message_before_it_in_its_thread() {
    let mut messages: Vec<MailboxMessage> = (3..8)
        .map(|days| received("t1", "a@vendor.test", None, &["INBOX"], days))
        .collect();
    messages.push(sent("t1", "books@accounting.example", "Fwd: About t1", 2));
    let month = observe(&messages, &[], now());
    let forwarded: Vec<_> = month
        .observed
        .iter()
        .filter(|message| !message.acts.is_empty())
        .map(|message| message.at)
        .collect();
    assert_eq!(forwarded, vec![days_ago(3)]);
}

#[test]
fn a_later_message_sent_in_the_thread_is_a_reply_and_not_an_archive() {
    let month = observe(
        &[
            received("t1", "a@vendor.test", None, &[], 3),
            sent("t1", "a@vendor.test", "Re: About t1", 2),
        ],
        &[],
        now(),
    );
    assert_eq!(only(&month).acts, acts(&[Act::Reply]));
}

#[test]
fn a_message_sent_before_it_arrived_is_not_its_reply() {
    let month = observe(
        &[
            received("t1", "a@vendor.test", None, &["INBOX"], 3),
            sent("t1", "a@vendor.test", "About t1", 4),
        ],
        &[],
        now(),
    );
    assert_eq!(only(&month).acts, acts(&[]));
}

#[test]
fn a_forward_names_each_recipient_outside_the_mailbox() {
    let mut forward = sent("t1", "Books@Accounting.example", "Fwd: About t1", 2);
    forward.to.push(OWNER.to_owned());
    let month = observe(
        &[
            received("t1", "a@vendor.test", None, &["INBOX"], 3),
            forward,
        ],
        &[],
        now(),
    );
    assert_eq!(
        only(&month).acts,
        acts(&[Act::Forward("books@accounting.example".to_owned())])
    );
}

#[test]
fn a_task_from_the_thread_is_a_task_with_its_project() {
    let thread = Uuid::now_v7();
    let mut message = received("t1", "a@vendor.test", None, &[], 3);
    message.macro_thread = Some(thread);
    let month = observe(
        &[message],
        &[EmailTask {
            thread,
            project: Some("project-1".to_owned()),
        }],
        now(),
    );
    let observed = only(&month);
    assert_eq!(observed.acts, acts(&[Act::Task]));
    assert_eq!(observed.task_project.as_deref(), Some("project-1"));
}

#[test]
fn sent_drafts_spam_trash_unsettled_and_undated_mail_is_left_out() {
    let mut undated = received("t5", "a@vendor.test", None, &[], 3);
    undated.at = None;
    let month = observe(
        &[
            sent("t0", "a@vendor.test", "Hello", 3),
            received("t1", "a@vendor.test", None, &["DRAFT"], 3),
            received("t2", "a@vendor.test", None, &["SPAM"], 3),
            received("t3", "a@vendor.test", None, &["TRASH"], 3),
            received("t4", "a@vendor.test", None, &["INBOX"], 0),
            undated,
        ],
        &[],
        now(),
    );
    assert!(month.observed.is_empty(), "{:?}", month.observed);
}

#[test]
fn the_mailbox_organization_is_its_own_domain_and_free_mail_is_none() {
    let mut personal = received("t1", "a@vendor.test", None, &[], 3);
    personal.inbox = free_mail("me");
    let month = observe(
        &[received("t1", "a@vendor.test", None, &[], 3), personal],
        &[],
        now(),
    );
    assert_eq!(month.own_domains, HashSet::from(["acme.test".to_owned()]));
}

#[test]
fn sender_keys_match_addresses_exactly_and_domains_with_subdomains() {
    let address = SenderKey::Address("billing@vendor.test".to_owned());
    assert!(address.matches(" Billing@Vendor.TEST "));
    assert!(!address.matches("support@vendor.test"));
    let domain = SenderKey::Domain("vendor.test".to_owned());
    assert!(domain.matches("a@vendor.test"));
    assert!(domain.matches("a@mail.vendor.test"));
    assert!(!domain.matches("a@notvendor.test"));
    assert!(!domain.matches("vendor.test"));
}

/// `count` messages from each of `senders`, labeled `label` and archived
/// when `agreeing` says so, one a day from `from_day` back.
fn stream(
    senders: &[(&str, Option<&str>)],
    count: i64,
    from_day: i64,
    labels: impl Fn(i64) -> Vec<&'static str>,
) -> Vec<MailboxMessage> {
    let mut messages = Vec::new();
    for (sender, name) in senders {
        for day in 0..count {
            let thread = format!("{sender}-{day}");
            messages.push(received(
                &thread,
                sender,
                *name,
                &labels(day),
                from_day + day,
            ));
        }
    }
    messages
}

fn rule<'a>(rules: &'a [MinedRule], act: &Act) -> Option<&'a MinedRule> {
    rules.iter().find(|rule| rule.act == *act)
}

#[test]
fn a_sender_labeled_consistently_is_one_rule_with_its_replay_and_newest_examples() {
    let messages = stream(
        &[("billing@vendor.test", Some("Vendor Billing"))],
        6,
        2,
        |_| vec!["INBOX", "Receipts"],
    );
    let month = observe(&messages, &[], now());
    let rules = mine(&month, &MineLimits::default());
    let label = Act::Label("Receipts".to_owned());
    let found = rule(&rules, &label).cloned();
    let Some(found) = found else {
        panic!("no label rule in {rules:?}");
    };
    assert_eq!(
        found.senders,
        vec![(
            SenderKey::Address("billing@vendor.test".to_owned()),
            "Vendor Billing".to_owned()
        )]
    );
    assert!(!found.skip_inbox);
    assert_eq!((found.replay.fires, found.replay.agreed), (6, 6));
    let examples: Vec<_> = found
        .replay
        .examples
        .iter()
        .map(|example| example.at)
        .collect();
    assert_eq!(examples, vec![days_ago(2), days_ago(3), days_ago(4)]);
    assert_eq!(found.replay.examples[0].from, "Vendor Billing");
}

#[test]
fn a_label_whose_mail_is_archived_skips_the_inbox_and_takes_the_archive_rule_over() {
    let messages = stream(&[("billing@vendor.test", None)], 6, 2, |_| vec!["Receipts"]);
    let rules = mine(&observe(&messages, &[], now()), &MineLimits::default());
    assert!(rule(&rules, &Act::Label("Receipts".to_owned())).is_some_and(|rule| rule.skip_inbox));
    assert!(rule(&rules, &Act::Archive).is_none(), "{rules:?}");
}

#[test]
fn a_rule_below_the_agreement_or_fires_is_dropped() {
    // 3 of 5 labeled: 60% agreement.
    let messages = stream(&[("billing@vendor.test", None)], 5, 2, |day| {
        if day < 3 {
            vec!["INBOX", "Receipts"]
        } else {
            vec!["INBOX"]
        }
    });
    let month = observe(&messages, &[], now());
    assert!(mine(&month, &MineLimits::default()).is_empty());
    let loose = MineLimits {
        agreement: 0.6,
        min_fires: 5,
    };
    assert_eq!(mine(&month, &loose).len(), 1);

    // 4 of 4 labeled, one fire short.
    let messages = stream(&[("billing@vendor.test", None)], 4, 2, |_| {
        vec!["INBOX", "Receipts"]
    });
    assert!(mine(&observe(&messages, &[], now()), &MineLimits::default()).is_empty());
}

#[test]
fn an_organization_with_several_senders_is_named_by_its_domain() {
    let messages = stream(
        &[
            ("a@vendor.test", None),
            ("b@vendor.test", None),
            ("c@mail.vendor.test", None),
        ],
        2,
        2,
        |_| vec!["INBOX", "Vendors"],
    );
    let rules = mine(&observe(&messages, &[], now()), &MineLimits::default());
    let found = rule(&rules, &Act::Label("Vendors".to_owned()));
    assert_eq!(
        found.map(|rule| rule.senders.clone()),
        Some(vec![(
            SenderKey::Domain("vendor.test".to_owned()),
            "vendor.test".to_owned()
        )])
    );
}

#[test]
fn free_mail_and_the_mailbox_organization_are_named_one_sender_at_a_time() {
    // A free mail provider's domain, spelled from the list so no real
    // address sits in the source.
    let (ann, bo) = (free_mail("a"), free_mail("b"));
    let messages = stream(
        &[
            (ann.as_str(), Some("Ann")),
            (bo.as_str(), None),
            ("c@acme.test", None),
            ("d@acme.test", None),
        ],
        3,
        2,
        |_| vec!["INBOX", "People"],
    );
    let rules = mine(&observe(&messages, &[], now()), &MineLimits::default());
    let senders: Vec<_> = rule(&rules, &Act::Label("People".to_owned()))
        .map(|rule| rule.senders.clone())
        .unwrap_or_default();
    assert_eq!(
        senders,
        vec![
            (SenderKey::Address(ann.clone()), "Ann".to_owned()),
            (SenderKey::Address(bo.clone()), "b".to_owned()),
            (SenderKey::Address("c@acme.test".to_owned()), "c".to_owned()),
            (SenderKey::Address("d@acme.test".to_owned()), "d".to_owned()),
        ]
    );
}

#[test]
fn a_sender_the_person_treats_differently_is_left_out_of_the_rule() {
    let mut messages = stream(&[("billing@vendor.test", None)], 6, 2, |_| {
        vec!["INBOX", "Receipts"]
    });
    messages.extend(stream(&[("news@other.test", None)], 6, 2, |_| {
        vec!["INBOX"]
    }));
    let rules = mine(&observe(&messages, &[], now()), &MineLimits::default());
    let found = rule(&rules, &Act::Label("Receipts".to_owned()));
    assert!(found.is_some_and(|rule| !rule.fires_on("news@other.test")));
}

#[test]
fn a_task_rule_takes_the_project_nearly_every_task_is_in() {
    let tasks: Vec<_> = (0..5).map(|_| Uuid::now_v7()).collect();
    let messages: Vec<_> = tasks
        .iter()
        .enumerate()
        .map(|(day, thread)| {
            let mut message = received(
                &format!("t{day}"),
                "ops@client.test",
                None,
                &["INBOX"],
                2 + day as i64,
            );
            message.macro_thread = Some(*thread);
            message
        })
        .collect();
    let email_tasks: Vec<_> = tasks
        .iter()
        .map(|thread| EmailTask {
            thread: *thread,
            project: Some("project-1".to_owned()),
        })
        .collect();
    let rules = mine(
        &observe(&messages, &email_tasks, now()),
        &MineLimits::default(),
    );
    assert_eq!(
        rule(&rules, &Act::Task).and_then(|rule| rule.project.clone()),
        Some("project-1".to_owned())
    );
}

#[test]
fn a_rule_drawn_from_early_mail_is_replayed_on_later_mail() {
    let messages = stream(&[("billing@vendor.test", None)], 12, 2, |day| {
        // The newest two weren't labeled.
        if day < 2 {
            vec!["INBOX"]
        } else {
            vec!["INBOX", "Receipts"]
        }
    });
    let month = observe(&messages, &[], now());
    let (early, late) = month.split(days_ago(7));
    assert_eq!((early.observed.len(), late.observed.len()), (6, 6));
    let rules = mine(&early, &MineLimits::default());
    let Some(found) = rule(&rules, &Act::Label("Receipts".to_owned())) else {
        panic!("no rule in {rules:?}");
    };
    let later = replay(found, &late);
    assert_eq!((later.fires, later.agreed), (6, 4));
}

#[test]
fn rules_are_capped_best_first() {
    let mut messages = Vec::new();
    for (index, label) in ["A", "B", "C", "D", "E", "F", "G"].iter().enumerate() {
        let sender = format!("s{index}@vendor{index}.test");
        let label: &'static str = label;
        messages.extend(stream(
            &[(sender.as_str(), None)],
            5 + index as i64,
            2,
            move |_| vec!["INBOX", label],
        ));
    }
    let rules = mine(&observe(&messages, &[], now()), &MineLimits::default());
    let labels: Vec<_> = rules.iter().map(|rule| rule.act.clone()).collect();
    assert_eq!(
        labels,
        ["G", "F", "E", "D", "C", "B"]
            .iter()
            .map(|label| Act::Label((*label).to_owned()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn many_labels_leave_room_for_the_mail_they_answer() {
    let mut messages = Vec::new();
    for (index, label) in ["A", "B", "C", "D", "E", "F", "G"].iter().enumerate() {
        let sender = format!("s{index}@vendor{index}.test");
        let label: &'static str = label;
        messages.extend(stream(
            &[(sender.as_str(), None)],
            8 + index as i64,
            2,
            move |_| vec!["INBOX", label],
        ));
    }
    for day in 0..6 {
        let subject = format!("question {day}");
        messages.push(received(
            &subject,
            "asks@client.test",
            None,
            &["INBOX"],
            3 + day,
        ));
        messages.push(sent(
            &subject,
            "asks@client.test",
            &format!("Re: {subject}"),
            2 + day,
        ));
    }
    let rules = mine(&observe(&messages, &[], now()), &MineLimits::default());
    let kinds: Vec<_> = rules.iter().map(|rule| rule.act.kind()).collect();
    assert_eq!(
        kinds,
        ["label", "reply", "label", "label", "label", "label"]
    );
    assert_eq!(rules[0].act, Act::Label("G".to_owned()));
}

#[test]
fn the_month_reaches_back_to_its_oldest_message() {
    let messages = [
        received("a", "a@vendor.test", None, &["INBOX"], 2),
        received("b", "b@vendor.test", None, &["INBOX"], 12),
    ];
    assert_eq!(observe(&messages, &[], now()).days, 12);
    let old = [received("c", "c@vendor.test", None, &[], 45)];
    assert_eq!(observe(&old, &[], now()).days, MONTH_DAYS);
    assert_eq!(observe(&[], &[], now()).days, MONTH_DAYS);
}

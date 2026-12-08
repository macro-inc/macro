use super::*;

fn sender(thread_id: Uuid, email: &str, name: Option<&str>) -> ThreadSender {
    ThreadSender {
        thread_id,
        email_address: email.to_string(),
        name: name.map(str::to_string),
    }
}

#[test]
fn thread_senders_keep_the_first_of_each_email_and_name_in_order() {
    let first = Uuid::now_v7();
    let second = Uuid::now_v7();

    let grouped = group_thread_senders(vec![
        sender(first, "a@example.com", Some("A")),
        sender(first, "b@example.com", None),
        sender(second, "a@example.com", Some("A")),
        sender(first, "a@example.com", Some("A")),
        sender(first, "a@example.com", Some("Alias")),
    ]);

    assert_eq!(
        grouped[&first],
        vec![
            ("a@example.com".to_string(), Some("A".to_string())),
            ("b@example.com".to_string(), None),
            ("a@example.com".to_string(), Some("Alias".to_string())),
        ]
    );
    assert_eq!(
        grouped[&second],
        vec![("a@example.com".to_string(), Some("A".to_string()))]
    );
}

#[test]
fn top_sent_reads_five_times_the_limit_and_keeps_the_first_personal_ones() {
    assert_eq!(top_sent_window(3), 15);
    assert_eq!(top_sent_window(usize::MAX), i64::MAX);

    let emails = vec![
        "noreply@example.com".to_string(),
        "a@example.com".to_string(),
        "b@example.com".to_string(),
        "c@example.com".to_string(),
    ];
    assert_eq!(
        top_sent_emails(emails, 2),
        vec!["a@example.com".to_string(), "b@example.com".to_string()]
    );
}

#[test]
fn sent_contact_emails_fold_plus_aliases_and_drop_automated_ones() {
    let emails = vec![
        "a+news@example.com".to_string(),
        "a@example.com".to_string(),
        "noreply@example.com".to_string(),
    ];

    let kept = sent_contact_emails(emails);

    assert!(kept.contains(&"a@example.com".to_string()));
    assert!(!kept.iter().any(|email| email.starts_with("noreply")));
    assert!(!kept.iter().any(|email| email.contains('+')));
}

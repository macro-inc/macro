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
fn sent_contact_emails_keep_plus_tags_and_drop_automated_ones_sorted_and_distinct() {
    let emails = vec![
        " B@example.com ".to_string(),
        "a+news@example.com".to_string(),
        "a@example.com".to_string(),
        "b@example.com".to_string(),
        "noreply@example.com".to_string(),
    ];

    assert_eq!(
        sent_contact_emails(emails),
        vec![
            "a+news@example.com".to_string(),
            "a@example.com".to_string(),
            "b@example.com".to_string(),
        ]
    );
}

#[test]
fn contact_name_lookup_keys_dedupe_lowercase_and_cap_the_probes() {
    assert_eq!(
        contact_name_lookup_keys(&[], &["a@example.com".into()]),
        None
    );
    let link = Uuid::now_v7();
    assert_eq!(contact_name_lookup_keys(&[link], &[]), None);
    assert_eq!(contact_name_lookup_keys(&[link], &["  ".into()]), None);

    let (links, emails) = contact_name_lookup_keys(
        &[link, link],
        &[
            " A@Example.com".into(),
            "a@example.com".into(),
            "b@example.com".into(),
        ],
    )
    .expect("keys");
    assert_eq!(links, vec![link]);
    assert_eq!(
        emails,
        vec!["a@example.com".to_string(), "b@example.com".to_string()]
    );

    let many_links: Vec<Uuid> = (0..40).map(|_| Uuid::now_v7()).collect();
    let many_emails: Vec<String> = (0..300).map(|i| format!("u{i}@example.com")).collect();
    let (links, emails) = contact_name_lookup_keys(&many_links, &many_emails).expect("keys");
    assert_eq!(links.len(), MAX_CONTACT_NAME_LOOKUP_LINKS);
    assert_eq!(
        emails.len(),
        MAX_CONTACT_NAME_LOOKUP_PAIRS / MAX_CONTACT_NAME_LOOKUP_LINKS
    );

    let (_, emails) = contact_name_lookup_keys(&[link], &many_emails).expect("keys");
    assert_eq!(emails.len(), MAX_CONTACT_NAME_LOOKUP_EMAILS);
}

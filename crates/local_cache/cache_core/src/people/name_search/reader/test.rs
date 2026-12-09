use super::*;
use crate::engine::HydrationScope;
const VERSION: PeopleReadVersion = PeopleReadVersion {
    contacts: Uuid::from_u128(10),
    context: Uuid::from_u128(11),
};

fn request(query: &str, mode: PeopleMode, limit: usize) -> PeopleSearch {
    PeopleSearch {
        scope: HydrationScope {
            identity: "macro|viewer@example.com".into(),
            storage_generation: Uuid::from_u128(1),
            contact_fence: None,
        },
        mode,
        query: query.into(),
        excluded: vec![],
        sender_domain: None,
        limit,
        now_ms: 0,
        cursor: None,
        list_priority: vec![],
        only_listed: false,
        affinity_profile: None,
        match_local_part: None,
        exclude_automated: None,
    }
}
fn person(
    request: &PeopleSearch,
    id: &str,
    name: &str,
    time: i64,
    dm: Option<Uuid>,
) -> (EntityKey<'static>, Record) {
    let facts = PersonFacts {
        last_interaction_ms: Some(time),
        direct_message: dm.map(|id| crate::people::DirectMessageFacts {
            id,
            name: "Conversation".into(),
            timestamp_ms: time,
        }),
        secondary_inbox: false,
        macro_frecency_ms: None,
        email_frecency_ms: None,
    };
    (
        crate::people::contact_key(&request.scope.identity, id),
        Record {
            fields: [
                ("userId".into(), CacheValue::String(id.into())),
                (
                    "email".into(),
                    CacheValue::String(id.strip_prefix("macro|").unwrap().into()),
                ),
                ("name".into(), CacheValue::String(name.into())),
                (
                    CONTEXT_FIELD.into(),
                    CacheValue::opaque(
                        &serde_json::to_value(StoredFacts {
                            epoch: Uuid::from_u128(2),
                            facts,
                        })
                        .unwrap(),
                    ),
                ),
            ]
            .into(),
        },
    )
}
#[test]
fn tiers_then_recency_then_identity_and_bounded_duplicate_handling() {
    let request = request("jo", PeopleMode::Recipient, 3);
    let rows = [
        person(&request, "macro|a@example.com", "Jo", 1, None),
        person(&request, "macro|c@example.com", "John", 20, None),
        person(&request, "macro|b@example.com", "John", 20, None),
        person(&request, "macro|d@example.com", "Banjo", 100, None),
    ];
    let mut read = NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).unwrap();
    for _ in 0..3 {
        for (key, record) in rows.iter().rev() {
            read.push(key, record, None);
            assert!(read.best.len() <= 4);
        }
    }
    let PeopleSearchResult::Page {
        people,
        next_cursor,
        ..
    } = read.finish().unwrap()
    else {
        panic!("page");
    };
    assert_eq!(
        people
            .iter()
            .map(|p| p.user_id.as_ref())
            .collect::<Vec<_>>(),
        [
            "macro|a@example.com",
            "macro|b@example.com",
            "macro|c@example.com"
        ]
    );
    let mut next = request.clone();
    next.cursor = next_cursor;
    let mut read = NameSearchRead::new(&next, Uuid::from_u128(2), VERSION).unwrap();
    for (k, r) in &rows {
        read.push(k, r, None);
    }
    let PeopleSearchResult::Page {
        people,
        next_cursor,
        ..
    } = read.finish().unwrap()
    else {
        panic!("page");
    };
    assert_eq!(people[0].name, "Banjo");
    assert!(next_cursor.is_none());
    assert!(NameSearchRead::new(&next, Uuid::from_u128(3), VERSION).is_err());
    next.query = "john".into();
    assert!(NameSearchRead::new(&next, Uuid::from_u128(2), VERSION).is_err());
}
#[test]
fn earlier_eligible_dm_alias_does_not_reappear_on_a_later_tier() {
    let request = request("jo", PeopleMode::Command, 1);
    let dm = Uuid::from_u128(9);
    let rows = [
        person(&request, "macro|a@example.com", "Jo", 1, Some(dm)),
        person(&request, "macro|b@example.com", "John", 2, Some(dm)),
        person(&request, "macro|c@example.com", "John", 3, None),
    ];
    let mut read = NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).unwrap();
    for (k, r) in &rows {
        read.push(k, r, None);
    }
    let PeopleSearchResult::Page {
        people,
        next_cursor,
        ..
    } = read.finish().unwrap()
    else {
        panic!("page");
    };
    assert_eq!(people[0].user_id.as_ref(), "macro|a@example.com");
    let mut request = request;
    request.cursor = next_cursor;
    request.limit = 2;
    let mut read = NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).unwrap();
    for (k, r) in &rows {
        read.push(k, r, None);
    }
    for (k, r) in &rows {
        read.note_prior_alias(k, r);
    }
    let PeopleSearchResult::Page { people, .. } = read.finish().unwrap() else {
        panic!("page");
    };
    assert_eq!(people.len(), 1);
    assert_eq!(people[0].user_id.as_ref(), "macro|c@example.com");
}
#[test]
fn eligibility_preserves_self_pin_automated_addresses_and_foreign_keys() {
    let request = request("", PeopleMode::Property, 2);
    let own = person(&request, &request.scope.identity, "Viewer", 0, None);
    let other = person(&request, "macro|other@example.com", "Other", 100, None);
    let mut read = NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).unwrap();
    read.push(&other.0, &other.1, None);
    read.push(&own.0, &own.1, None);
    read.push(
        &crate::people::contact_key("macro|foreign@example.com", "macro|other@example.com"),
        &other.1,
        None,
    );
    let PeopleSearchResult::Page { people, .. } = read.finish().unwrap() else {
        panic!("page");
    };
    assert_eq!(people.len(), 2);
    assert_eq!(people[0].user_id.as_ref(), request.scope.identity);
    for (address, query, expected) in [
        ("notifications@example.com", "notice", 0),
        ("notifications@example.com", "notifications@example.com", 1),
        ("review@noreply.example.com", "notice", 0),
        (
            "review@noreply.example.com",
            "review@noreply.example.com",
            1,
        ),
    ] {
        let request = super::test::request(query, PeopleMode::Recipient, 2);
        let row = person(&request, &format!("macro|{address}"), "Notice", 0, None);
        let mut read = NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).unwrap();
        read.push(&row.0, &row.1, None);
        let PeopleSearchResult::Page { people, .. } = read.finish().unwrap() else {
            panic!("page");
        };
        assert_eq!(people.len(), expected, "{address} {query}");
    }
}
#[test]
fn messaged_word_start_matches_lead_strangers_with_exact_names_in_every_mode() {
    // Two strangers named exactly "Rhea" and a "Rhea Okafor" the viewer
    // messages: the person the viewer messages leads.
    let strangers = [
        ("macro|rhea+1@example.com", Some("Rhea"), None),
        ("macro|rhea@example.org", Some("rhea"), None),
        (
            "macro|rhea.okafor@example.com",
            Some("Rhea Okafor"),
            Some(500),
        ),
    ];
    // Messaged people first, by name tier and then recency; then the never
    // messaged by name tier; a contains-only match last, however recent.
    let groups = [
        ("macro|rhea@example.com", Some("Rhea"), None),
        ("macro|rhea+old@example.com", None, None),
        (
            "macro|rhea.okafor@example.com",
            Some("Rhea Okafor"),
            Some(100),
        ),
        ("macro|rhea+agent@example.com", None, Some(300)),
        ("macro|rhea.lee@example.com", Some("Rhea Lee"), Some(50)),
        ("macro|andrhea@example.com", Some("Andrhea"), Some(900)),
    ];
    for mode in [
        PeopleMode::Mention,
        PeopleMode::Command,
        PeopleMode::Property,
        PeopleMode::Recipient,
    ] {
        for (rows, expected) in [
            (
                &strangers[..],
                &[
                    ("macro|rhea.okafor@example.com", 5, 500),
                    ("macro|rhea+1@example.com", 3, 0),
                    ("macro|rhea@example.org", 3, 0),
                ][..],
            ),
            (
                &groups[..],
                &[
                    ("macro|rhea.okafor@example.com", 5, 100),
                    ("macro|rhea.lee@example.com", 5, 50),
                    ("macro|rhea+agent@example.com", 4, 300),
                    ("macro|rhea@example.com", 3, 0),
                    ("macro|rhea+old@example.com", 2, 0),
                    ("macro|andrhea@example.com", 1, 900),
                ][..],
            ),
        ] {
            let request = request("rhea", mode, 10);
            let records = rows
                .iter()
                .map(|(id, name, time)| {
                    let (key, mut record) = person(&request, id, "", time.unwrap_or(0), None);
                    record.fields.insert(
                        "name".into(),
                        name.map_or(CacheValue::Null, |name| CacheValue::String(name.into())),
                    );
                    if time.is_none() {
                        record.fields.remove(CONTEXT_FIELD);
                    }
                    (key, record)
                })
                .collect::<Vec<_>>();
            let mut read = NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).unwrap();
            for (key, record) in &records {
                read.push(key, record, None);
            }
            let PeopleSearchResult::Page { people, .. } = read.finish().unwrap() else {
                panic!("page");
            };
            assert_eq!(
                people
                    .iter()
                    .map(|p| (p.user_id.as_ref(), p.match_rank, p.timestamp_ms))
                    .collect::<Vec<_>>(),
                expected,
                "{mode:?}"
            );
        }
    }
}
fn listed(
    request: &PeopleSearch,
    id: &str,
    name: &str,
    time: i64,
    lists: &[&str],
) -> (EntityKey<'static>, Record) {
    let (key, mut record) = person(request, id, name, time, None);
    record.fields.insert(
        "lists".into(),
        CacheValue::List(
            lists
                .iter()
                .map(|list| CacheValue::String((*list).into()))
                .collect(),
        ),
    );
    (key, record)
}
fn mention_priority() -> Vec<Vec<String>> {
    vec![
        vec!["teammates".into()],
        vec!["interacted".into(), "invited".into()],
        vec!["gmail".into(), "outlook".into()],
    ]
}
fn listed_ids(request: &PeopleSearch, rows: &[(EntityKey<'static>, Record)]) -> Vec<(String, u8)> {
    let mut request = request.clone();
    let mut listed = vec![];
    loop {
        let mut read = NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).unwrap();
        for (key, record) in rows.iter().rev() {
            read.push(key, record, None);
        }
        let PeopleSearchResult::Page {
            people,
            next_cursor,
            ..
        } = read.finish().unwrap()
        else {
            panic!("page");
        };
        listed.extend(
            people
                .into_iter()
                .map(|p| (p.user_id.to_string(), p.match_rank)),
        );
        let Some(cursor) = next_cursor else {
            return listed;
        };
        request.cursor = Some(cursor);
    }
}
#[test]
fn list_groups_order_people_within_each_tier_before_recency() {
    let mut request = request("", PeopleMode::Mention, 1);
    request.list_priority = mention_priority();
    let rows = [
        listed(
            &request,
            "macro|stranger@example.com",
            "Rheanna Stranger",
            5000,
            &[],
        ),
        listed(
            &request,
            "macro|custom@example.com",
            "Rheanna Custom",
            4000,
            &["custom:1"],
        ),
        listed(&request, "macro|gmail@example.com", "Rhea", 0, &["gmail"]),
        listed(
            &request,
            "macro|recent.gmail@example.com",
            "Rheanna Recent",
            3000,
            &["outlook"],
        ),
        listed(
            &request,
            "macro|invited@example.com",
            "Rheanna Invited",
            0,
            &["invited"],
        ),
        listed(
            &request,
            "macro|chat@example.com",
            "Rheanna Chat",
            2000,
            &["interacted"],
        ),
        listed(
            &request,
            "macro|teammate@example.com",
            "Rheanna Mate",
            0,
            &["teammates"],
        ),
        listed(
            &request,
            "macro|both@example.com",
            "Rheanna Both",
            0,
            &["gmail", "teammates"],
        ),
    ];
    // An empty query is one tier: the first group a person's lists reach,
    // then recency. Unknown keys and no lists both come last.
    assert_eq!(
        listed_ids(&request, &rows),
        [
            ("macro|both@example.com".to_owned(), 0),
            ("macro|teammate@example.com".to_owned(), 0),
            ("macro|chat@example.com".to_owned(), 0),
            ("macro|invited@example.com".to_owned(), 0),
            ("macro|recent.gmail@example.com".to_owned(), 0),
            ("macro|gmail@example.com".to_owned(), 0),
            ("macro|stranger@example.com".to_owned(), 0),
            ("macro|custom@example.com".to_owned(), 0),
        ]
    );
    request.only_listed = true;
    assert_eq!(
        listed_ids(&request, &rows)
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        [
            "macro|both@example.com",
            "macro|teammate@example.com",
            "macro|chat@example.com",
            "macro|invited@example.com",
            "macro|recent.gmail@example.com",
            "macro|gmail@example.com",
        ]
    );

    // Among names starting with the query the group decides first: the exact
    // name in the email group follows teammates whose name only starts with
    // the query, and leads the word-prefix match of its own group. A list
    // order supersedes the messaged split, so the group decides before
    // recency.
    request.only_listed = false;
    request.query = "rhea".into();
    assert_eq!(
        listed_ids(&request, &rows),
        [
            ("macro|both@example.com".to_owned(), 2),
            ("macro|teammate@example.com".to_owned(), 2),
            ("macro|chat@example.com".to_owned(), 2),
            ("macro|invited@example.com".to_owned(), 2),
            ("macro|gmail@example.com".to_owned(), 3),
            ("macro|recent.gmail@example.com".to_owned(), 2),
            ("macro|stranger@example.com".to_owned(), 2),
            ("macro|custom@example.com".to_owned(), 2),
        ]
    );

    // Without a priority, lists change nothing and the messaged split stays.
    request.list_priority = vec![];
    assert_eq!(
        listed_ids(&request, &rows)[..2],
        [
            ("macro|stranger@example.com".to_owned(), 4),
            ("macro|custom@example.com".to_owned(), 4),
        ]
    );
    request.query = String::new();
    assert_eq!(
        listed_ids(&request, &rows)
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        [
            "macro|stranger@example.com",
            "macro|custom@example.com",
            "macro|recent.gmail@example.com",
            "macro|chat@example.com",
            "macro|both@example.com",
            "macro|gmail@example.com",
            "macro|invited@example.com",
            "macro|teammate@example.com",
        ]
    );
}
#[test]
fn list_group_leads_exact_over_word_prefix_but_not_contains_or_address() {
    let mut request = request("sam", PeopleMode::Mention, 1);
    request.list_priority = mention_priority();
    let rows = [
        listed(
            &request,
            "macro|samantha@example.com",
            "Samantha Mate",
            0,
            &["teammates"],
        ),
        listed(&request, "macro|sam@example.com", "Sam", 900, &["gmail"]),
        listed(&request, "macro|sam.old@example.com", "Sam", 0, &["gmail"]),
        listed(
            &request,
            "macro|sammy@example.com",
            "Sammy Mail",
            800,
            &["gmail"],
        ),
        listed(
            &request,
            "macro|chat@example.com",
            "Samuel Chat",
            0,
            &["interacted"],
        ),
        listed(&request, "macro|nobody@example.com", "Sam", 700, &[]),
        listed(
            &request,
            "macro|isam@example.com",
            "Isam Mate",
            950,
            &["teammates"],
        ),
        listed(
            &request,
            "macro|jo.sam@example.com",
            "Jo",
            990,
            &["teammates"],
        ),
    ];
    // Limit 1 makes every person a page boundary, including the boundaries
    // between groups of the word-start tier and between exact and prefix
    // inside one group: nobody repeats or goes missing.
    let order = listed_ids(&request, &rows);
    assert_eq!(
        order,
        [
            ("macro|samantha@example.com".to_owned(), 2),
            ("macro|chat@example.com".to_owned(), 2),
            ("macro|sam@example.com".to_owned(), 3),
            ("macro|sam.old@example.com".to_owned(), 3),
            ("macro|sammy@example.com".to_owned(), 2),
            ("macro|nobody@example.com".to_owned(), 3),
            // A contains-only teammate never precedes a word-start match, nor
            // an address-only teammate a contains-only one.
            ("macro|isam@example.com".to_owned(), 1),
            ("macro|jo.sam@example.com".to_owned(), 0),
        ]
    );
    let mut whole = request.clone();
    whole.limit = 20;
    assert_eq!(listed_ids(&whole, &rows), order);

    // After a word-prefix continuation in the first group, exact names in
    // later groups are still ahead, so the exact stage stays reachable.
    let mut read = NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).unwrap();
    read.push(&rows[0].0, &rows[0].1, None);
    read.push(&rows[4].0, &rows[4].1, None);
    let PeopleSearchResult::Page { next_cursor, .. } = read.finish().unwrap() else {
        panic!("page");
    };
    let mut next = request.clone();
    next.cursor = next_cursor;
    let read = NameSearchRead::new(&next, Uuid::from_u128(2), VERSION).unwrap();
    assert_eq!(
        read.stages(),
        [
            NameStage::ExactName,
            NameStage::WordPrefix,
            NameStage::Contains,
            NameStage::Address,
        ]
    );
    assert_eq!(read.scan_start(NameStage::ExactName, 0), ScanStart::Skip);
    assert_eq!(read.scan_start(NameStage::ExactName, 1), ScanStart::First);
    assert!(matches!(
        read.scan_start(NameStage::WordPrefix, 0),
        ScanStart::After(_)
    ));

    // Without a list order the same people keep the name stage first.
    request.list_priority = vec![];
    assert_eq!(
        listed_ids(&request, &rows),
        [
            ("macro|sam@example.com".to_owned(), 5),
            ("macro|nobody@example.com".to_owned(), 5),
            ("macro|sammy@example.com".to_owned(), 4),
            ("macro|sam.old@example.com".to_owned(), 3),
            ("macro|chat@example.com".to_owned(), 2),
            ("macro|samantha@example.com".to_owned(), 2),
            ("macro|isam@example.com".to_owned(), 1),
            ("macro|jo.sam@example.com".to_owned(), 0),
        ]
    );
}
#[test]
fn list_priority_is_bounded_and_part_of_the_cursor() {
    let mut request = request("", PeopleMode::Mention, 1);
    request.list_priority = vec![vec!["teammates".into()]; MAX_LIST_GROUPS + 1];
    assert!(NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).is_err());
    request.list_priority = vec![vec![String::new()]];
    assert!(NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).is_err());
    request.list_priority = vec![vec!["x".repeat(MAX_LIST_KEY_BYTES + 1)]];
    assert!(NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).is_err());

    // However many lists a contact is in, the one a caller ranks by counts.
    request.list_priority = vec![vec!["teammates".into()]];
    let customs = (0..70)
        .map(|i| format!("custom:{i:02}"))
        .collect::<Vec<_>>();
    let mut lists = customs.iter().map(String::as_str).collect::<Vec<_>>();
    lists.push("teammates");
    let many = [listed(
        &request,
        "macro|many@example.com",
        "Many",
        0,
        &lists,
    )];
    request.only_listed = true;
    assert_eq!(listed_ids(&request, &many).len(), 1);
    request.only_listed = false;

    request.list_priority = mention_priority();
    let rows = [
        listed(&request, "macro|a@example.com", "A", 0, &["teammates"]),
        listed(&request, "macro|b@example.com", "B", 0, &["gmail"]),
    ];
    let mut read = NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).unwrap();
    for (key, record) in &rows {
        read.push(key, record, None);
    }
    let PeopleSearchResult::Page { next_cursor, .. } = read.finish().unwrap() else {
        panic!("page");
    };
    request.cursor = next_cursor;
    request.only_listed = true;
    assert!(NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).is_err());
    request.only_listed = false;
    request.list_priority.reverse();
    assert!(NameSearchRead::new(&request, Uuid::from_u128(2), VERSION).is_err());
}

fn unified_person(
    request: &PeopleSearch,
    id: &str,
    name: &str,
    macro_frecency_ms: Option<i64>,
    email_frecency_ms: Option<i64>,
    lists: &[&str],
) -> (EntityKey<'static>, Record) {
    let mut fields: std::collections::BTreeMap<String, CacheValue> = [
        ("userId".into(), CacheValue::String(id.into())),
        (
            "email".into(),
            CacheValue::String(id.strip_prefix("macro|").unwrap().into()),
        ),
        ("name".into(), CacheValue::String(name.into())),
    ]
    .into_iter()
    .collect();
    if !lists.is_empty() {
        fields.insert(
            "lists".into(),
            CacheValue::List(
                lists
                    .iter()
                    .map(|&k| CacheValue::String(k.into()))
                    .collect(),
            ),
        );
    }
    if macro_frecency_ms.is_some() || email_frecency_ms.is_some() {
        let facts = PersonFacts {
            last_interaction_ms: macro_frecency_ms,
            direct_message: None,
            secondary_inbox: false,
            macro_frecency_ms,
            email_frecency_ms,
        };
        fields.insert(
            CONTEXT_FIELD.into(),
            CacheValue::opaque(
                &serde_json::to_value(StoredFacts {
                    epoch: Uuid::from_u128(2),
                    facts,
                })
                .unwrap(),
            ),
        );
    }
    (
        crate::people::contact_key(&request.scope.identity, id),
        Record { fields },
    )
}

#[test]
fn unified_profiles_blend_email_and_macro_activity_enforce_band_edges_and_preserve_legacy_modes() {
    const NOW: i64 = 1_796_500_000_000;
    const DAY: i64 = 86_400 * 1_000;

    let mut mail_req = request("jdo", PeopleMode::Recipient, 20);
    mail_req.affinity_profile = Some(AffinityProfile::Email);
    mail_req.match_local_part = Some(true);
    mail_req.exclude_automated = Some(true);

    let rows = [
        // Weekly email correspondent typed by local-part prefix (no @)
        unified_person(
            &mail_req,
            "macro|jdoe@example.com",
            "Jordan Doe",
            None,
            Some(NOW - 7 * DAY),
            &["gmail"],
        ),
        // Daily DM collaborator (never emailed): loses to weekly email in Email profile
        // (4x email = +60d shift), beats weekly email in General profile (2x Macro = +30d),
        // and beats stale 18-month-old email even in Email profile!
        unified_person(
            &mail_req,
            "macro|jdo.dm@example.com",
            "Jordan DailyDm",
            Some(NOW),
            None,
            &["teammates", "interacted"],
        ),
        // Stale one-off email from 18 months ago with exact local part
        unified_person(
            &mail_req,
            "macro|jdo@example.com",
            "Jdo StaleEmail",
            None,
            Some(NOW - 540 * DAY),
            &["gmail"],
        ),
        // Quiet teammate (0 activity) matching only by prefix -> Band 2 floor, still beats
        // passive contacts and exact-name strangers!
        unified_person(
            &mail_req,
            "macro|jdo.teammate@example.com",
            "Jdoer Teammate",
            None,
            None,
            &["teammates"],
        ),
        // Passive contact (shared channel / invited, 0 activity)
        unified_person(
            &mail_req,
            "macro|jdo.passive@example.com",
            "Jdoer Passive",
            None,
            None,
            &["interacted"],
        ),
        // Band 0 exact-name stranger -> must rank BELOW every Band 2 and Band 1 strong match,
        // and ABOVE a Band 2 active collaborator that matches by Contains only!
        unified_person(
            &mail_req,
            "macro|stranger.exact@example.com",
            "Jdo",
            None,
            None,
            &["gmail"],
        ),
        // Band 2 active collaborator matching by Contains only ("ajdoz") -> stays below Band 0 exact stranger!
        unified_person(
            &mail_req,
            "macro|contains.active@example.com",
            "Ajdoz Collaborator",
            Some(NOW),
            Some(NOW),
            &["teammates"],
        ),
        // Band 0 Contains-only stranger -> stays below Band 2 Contains!
        unified_person(
            &mail_req,
            "macro|contains.stranger@example.com",
            "Ajdoz Stranger",
            None,
            None,
            &["gmail"],
        ),
        // Domain-only address match -> rank 0 even when actively emailed
        unified_person(
            &mail_req,
            "macro|other@jdo-corp.example.com",
            "Other Corp",
            None,
            Some(NOW),
            &["gmail"],
        ),
        // Automated sender: hidden when exclude_automated = true, shown when false (Mail search)
        unified_person(
            &mail_req,
            "macro|noreply-jdo@example.com",
            "Jdo Notifications",
            None,
            None,
            &["gmail"],
        ),
    ];

    let mut mail_read = NameSearchRead::new(&mail_req, Uuid::from_u128(2), VERSION).unwrap();
    for (k, r) in &rows {
        mail_read.push(k, r, None);
    }
    let PeopleSearchResult::Page { people, .. } = mail_read.finish().unwrap() else {
        panic!("expected page");
    };
    assert_eq!(
        people
            .iter()
            .map(|p| (p.user_id.as_ref(), p.match_rank))
            .collect::<Vec<_>>(),
        vec![
            // Active Band 2 (pure blended frecency: weekly email > daily DM > 18mo stale email)
            ("macro|jdoe@example.com", 11),
            ("macro|jdo.dm@example.com", 11),
            ("macro|jdo@example.com", 11),
            // Quiet Band 2 teammate prefix beats Band 1 passive and Band 0 exact-name stranger
            ("macro|jdo.teammate@example.com", 8),
            // Band 1 passive prefix beats Band 0 exact-name stranger
            ("macro|jdo.passive@example.com", 5),
            // Band 0 exact-name stranger beats Band 2 Contains-only match
            ("macro|stranger.exact@example.com", 3),
            // Contains ordered by band then frecency
            ("macro|contains.active@example.com", 1),
            ("macro|contains.stranger@example.com", 1),
            // Address-only match last
            ("macro|other@jdo-corp.example.com", 0),
        ]
    );

    // General profile (2x Macro over email) flips daily DM ahead of weekly email-only,
    // while keeping weekly email-only in Band 2 ahead of strangers.
    let mut general_req = mail_req.clone();
    general_req.affinity_profile = Some(AffinityProfile::General);
    let mut general_read = NameSearchRead::new(&general_req, Uuid::from_u128(2), VERSION).unwrap();
    for (k, r) in &rows {
        general_read.push(k, r, None);
    }
    let PeopleSearchResult::Page { people, .. } = general_read.finish().unwrap() else {
        panic!("expected page");
    };
    assert_eq!(people[0].user_id.as_ref(), "macro|jdo.dm@example.com");
    assert_eq!(people[1].user_id.as_ref(), "macro|jdoe@example.com");

    // Mail search (`exclude_automated = Some(false)`): surfaces automated senders!
    let mut search_req = mail_req.clone();
    search_req.exclude_automated = Some(false);
    let mut search_read = NameSearchRead::new(&search_req, Uuid::from_u128(2), VERSION).unwrap();
    for (k, r) in &rows {
        search_read.push(k, r, None);
    }
    let PeopleSearchResult::Page { people, .. } = search_read.finish().unwrap() else {
        panic!("expected page");
    };
    assert!(
        people
            .iter()
            .any(|p| p.user_id.as_ref() == "macro|noreply-jdo@example.com")
    );

    // EmailPrefix (`jdo.teammate@`): band still beats tier across incomplete `@` prefixes.
    let mut at_req = mail_req.clone();
    at_req.query = "jdo.teammate@".into();
    let at_rows = [
        unified_person(
            &at_req,
            "macro|jdo.teammate@other.example.com",
            "Stranger",
            None,
            None,
            &[],
        ),
        unified_person(
            &at_req,
            "macro|jdo.teammate@example.com",
            "Teammate",
            None,
            None,
            &["teammates"],
        ),
    ];
    let mut at_read = NameSearchRead::new(&at_req, Uuid::from_u128(2), VERSION).unwrap();
    for (k, r) in &at_rows {
        at_read.push(k, r, None);
    }
    let PeopleSearchResult::Page { people, .. } = at_read.finish().unwrap() else {
        panic!("expected page");
    };
    assert_eq!(people[0].user_id.as_ref(), "macro|jdo.teammate@example.com");
    assert_eq!(people[0].match_rank, 10);
    assert_eq!(people[1].match_rank, 4);

    // Stranger / quiet-teammate tiebreak: ExactLocalPart > ExactName > Prefix when match_local_part is true,
    // while omitting options preserves policy-8 Recipient behavior.
    let mut sam_req = request("sam", PeopleMode::Recipient, 10);
    sam_req.affinity_profile = Some(AffinityProfile::Email);
    sam_req.match_local_part = Some(true);
    let sam_rows = [
        unified_person(
            &sam_req,
            "macro|sam@example.com",
            "River Brooks",
            None,
            None,
            &[],
        ),
        unified_person(
            &sam_req,
            "macro|sam+alt@example.com",
            "Sam Alt",
            None,
            None,
            &[],
        ),
        unified_person(
            &sam_req,
            "macro|samson@example.com",
            "Samson Smith",
            None,
            None,
            &[],
        ),
    ];
    let mut sam_read = NameSearchRead::new(&sam_req, Uuid::from_u128(2), VERSION).unwrap();
    for (k, r) in &sam_rows {
        sam_read.push(k, r, None);
    }
    let PeopleSearchResult::Page { people, .. } = sam_read.finish().unwrap() else {
        panic!("expected page");
    };
    assert_eq!(
        people
            .iter()
            .map(|p| (p.user_id.as_ref(), p.match_rank))
            .collect::<Vec<_>>(),
        vec![
            ("macro|sam@example.com", 4),
            ("macro|sam+alt@example.com", 3),
            ("macro|samson@example.com", 2),
        ]
    );

    let legacy_req = request("sam", PeopleMode::Recipient, 10);
    let mut legacy_read = NameSearchRead::new(&legacy_req, Uuid::from_u128(2), VERSION).unwrap();
    for (k, r) in &sam_rows {
        legacy_read.push(k, r, None);
    }
    let PeopleSearchResult::Page { people, .. } = legacy_read.finish().unwrap() else {
        panic!("expected page");
    };
    assert_eq!(
        people
            .iter()
            .map(|p| (p.user_id.as_ref(), p.match_rank))
            .collect::<Vec<_>>(),
        vec![
            ("macro|sam+alt@example.com", 3),
            ("macro|samson@example.com", 2),
            ("macro|sam@example.com", 0),
        ]
    );

    // Full typed address (Identity, priority 12) always stays on top.
    let mut identity_req = sam_req.clone();
    identity_req.query = "sam@example.com".into();
    let mut id_read = NameSearchRead::new(&identity_req, Uuid::from_u128(2), VERSION).unwrap();
    for (k, r) in &sam_rows {
        id_read.push(k, r, None);
    }
    let PeopleSearchResult::Page { people, .. } = id_read.finish().unwrap() else {
        panic!("expected page");
    };
    assert_eq!(people.len(), 1);
    assert_eq!(people[0].user_id.as_ref(), "macro|sam@example.com");
    assert_eq!(people[0].match_rank, 12);
}

#[test]
fn people_rank_timestamp_fits_within_js_safe_integer_range_across_all_bands() {
    const JS_MAX_SAFE_INTEGER: i64 = (1_i64 << 53) - 1;
    let empty_lists = std::collections::BTreeSet::new();
    let passive_lists = std::collections::BTreeSet::from(["interacted"]);
    let team_lists = std::collections::BTreeSet::from(["teammates"]);

    for profile in [
        AffinityProfile::General,
        AffinityProfile::Email,
        AffinityProfile::Command,
    ] {
        let stranger = people_rank_timestamp(profile, &PersonFacts::default(), &empty_lists);
        let passive = people_rank_timestamp(profile, &PersonFacts::default(), &passive_lists);
        let teammate = people_rank_timestamp(profile, &PersonFacts::default(), &team_lists);
        let active = people_rank_timestamp(
            profile,
            &PersonFacts {
                macro_frecency_ms: Some(1_796_000_000_000),
                email_frecency_ms: Some(1_796_000_000_000),
                ..Default::default()
            },
            &empty_lists,
        );
        let active_max = people_rank_timestamp(
            profile,
            &PersonFacts {
                macro_frecency_ms: Some(i64::MAX),
                email_frecency_ms: Some(i64::MAX),
                ..Default::default()
            },
            &team_lists,
        );

        assert_eq!(stranger, 0);
        assert!(stranger < passive);
        assert!(passive < teammate);
        assert!(teammate < active);
        assert!(active < active_max);
        assert!(active_max <= JS_MAX_SAFE_INTEGER);
    }
}

use super::*;
use chrono::TimeZone;

fn at(day: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, day, 12, 0, 0).unwrap()
}

fn sent(email: &str, day: u32) -> CorrespondentFact {
    CorrespondentFact {
        email: email.into(),
        sent: 1,
        last_sent: Some(at(day)),
        ..Default::default()
    }
}

fn received(email: &str, day: u32, message: Uuid) -> CorrespondentFact {
    CorrespondentFact {
        email: email.into(),
        received: 1,
        last_received: Some(at(day)),
        latest_inbound: Some(message),
        ..Default::default()
    }
}

const PERSONAL: &str = "gmail.com";
const PUBLIC_SUFFIX: &str = "co.uk";
const VENDOR: &str = "github.com";

fn rank(facts: Vec<CorrespondentFact>, bulk: &HashSet<Uuid>) -> EmailCorrespondents {
    let scan = CorrespondentScan {
        facts,
        internal_domains: vec!["ourco.example.com".into(), PERSONAL.into()],
        own_addresses: vec!["Me@Side.example.com".into(), format!("me@{PERSONAL}")],
        blocked_domains: vec!["Blocked.example.com".into()],
    };
    let internal = internal_domains(&scan.internal_domains, "me@ourco.example.com");
    rank_correspondents(
        group_correspondents(scan, "me@ourco.example.com"),
        bulk,
        Uuid::nil(),
        at(1),
        internal,
    )
}

fn groups(view: &EmailCorrespondents) -> Vec<(&str, EmailCorrespondentGroup)> {
    view.domains
        .iter()
        .map(|domain| (domain.domain.as_str(), domain.group))
        .collect()
}

#[test]
fn leaves_out_own_personal_internal_blocked_and_malformed_addresses() {
    let view = rank(
        vec![
            received("me@side.example.com", 3, Uuid::now_v7()),
            sent("colleague@side.example.com", 3),
            sent(&format!("me@{PERSONAL}"), 3),
            sent(&format!("x@{PUBLIC_SUFFIX}"), 3),
            sent(&format!("x@mail.{PERSONAL}"), 3),
            sent("bad_label@under_score.example.com", 3),
            sent("x@blocked.example.com", 3),
            sent("y@eu.blocked.example.com", 3),
            sent("z@notblocked.example.com", 3),
            sent("me@ourco.example.com", 3),
            sent("pat@ourco.example.com", 3),
            sent("lee@eu.ourco.example.com", 3),
            sent(&format!("friend@{PERSONAL}"), 3),
            sent("not-an-address", 3),
            sent("@acme.example.com", 3),
            sent("ann@localhost", 3),
            sent("ann@notourco.example.com", 3),
        ],
        &HashSet::new(),
    );
    assert_eq!(
        groups(&view),
        [
            ("notblocked.example.com", EmailCorrespondentGroup::YouWrote),
            ("notourco.example.com", EmailCorrespondentGroup::YouWrote),
            ("side.example.com", EmailCorrespondentGroup::YouWrote),
        ]
    );
    assert_eq!(view.total_domains, 3);
    let side = &view.domains[2];
    assert_eq!(
        side.people
            .iter()
            .map(|p| p.email.as_str())
            .collect::<Vec<_>>(),
        ["colleague@side.example.com"]
    );
}

#[test]
fn leaves_out_the_read_mailboxs_domain_when_no_member_uses_it() {
    let scan = CorrespondentScan {
        facts: vec![
            sent("colleague@sidebiz.example.com", 3),
            received("colleague@sidebiz.example.com", 4, Uuid::now_v7()),
            sent("lee@eu.sidebiz.example.com", 3),
            sent("ann@client.example.com", 3),
        ],
        internal_domains: vec![],
        own_addresses: vec![],
        blocked_domains: vec![],
    };
    let view = rank_correspondents(
        group_correspondents(scan, " Me@SideBiz.example.com "),
        &HashSet::new(),
        Uuid::nil(),
        at(1),
        Vec::new(),
    );
    assert_eq!(
        groups(&view),
        [("client.example.com", EmailCorrespondentGroup::YouWrote)]
    );
}

#[test]
fn groups_a_domain_by_how_its_people_and_the_member_correspond() {
    let view = rank(
        vec![
            sent("pat@acme.example.com", 5),
            received("pat@acme.example.com", 4, Uuid::now_v7()),
            received("sam@prospect.example.com", 6, Uuid::now_v7()),
            sent("kim@quiet.example.com", 7),
            sent("ops@robots.example.com", 2),
            received("noreply@robots.example.com", 8, Uuid::now_v7()),
            sent("dana@vendor.example.com", 3),
            received("noreply@vendor.example.com", 9, Uuid::now_v7()),
            received(&format!("team@{VENDOR}"), 9, Uuid::now_v7()),
        ],
        &HashSet::new(),
    );
    assert_eq!(
        groups(&view),
        [
            ("acme.example.com", EmailCorrespondentGroup::TwoWay),
            ("prospect.example.com", EmailCorrespondentGroup::TheyWrote),
            ("quiet.example.com", EmailCorrespondentGroup::YouWrote),
            ("vendor.example.com", EmailCorrespondentGroup::YouWrote),
            ("robots.example.com", EmailCorrespondentGroup::YouWrote),
            (VENDOR, EmailCorrespondentGroup::Automated),
        ],
        "an automated sender neither makes a domain two-way nor lifts its rank; a generic vendor domain is automated"
    );
}

#[test]
fn a_domain_is_two_way_only_when_one_person_wrote_both_ways() {
    let mut bulk = HashSet::new();
    let newsletter = Uuid::now_v7();
    bulk.insert(newsletter);
    let view = rank(
        vec![
            sent("alice@split.example.com", 5),
            received("bob@split.example.com", 4, Uuid::now_v7()),
            sent("dana@vendor.example.com", 3),
            received("news@vendor.example.com", 6, newsletter),
            sent("pat@exchange.example.com", 2),
            received("pat@exchange.example.com", 1, Uuid::now_v7()),
        ],
        &bulk,
    );
    assert_eq!(
        groups(&view),
        [
            ("exchange.example.com", EmailCorrespondentGroup::TwoWay),
            ("split.example.com", EmailCorrespondentGroup::TheyWrote),
            ("vendor.example.com", EmailCorrespondentGroup::Automated),
        ],
        "an unanswered mail to one person and a cold inbound from another is not an exchange, and such a domain still gets the bulk check"
    );
}

#[test]
fn a_domain_with_only_automated_addresses_is_automated() {
    let view = rank(
        vec![
            sent("noreply@alerts.example.com", 3),
            received("notifications@alerts.example.com", 4, Uuid::now_v7()),
        ],
        &HashSet::new(),
    );
    assert_eq!(
        groups(&view),
        [("alerts.example.com", EmailCorrespondentGroup::Automated)]
    );
}

#[test]
fn merges_an_address_seen_in_sent_and_inbound_mail() {
    let message = Uuid::now_v7();
    let view = rank(
        vec![
            sent("Pat@Acme.example.com", 3),
            CorrespondentFact {
                name: Some("Pat Example".into()),
                ..received("pat@acme.example.com", 5, message)
            },
        ],
        &HashSet::new(),
    );
    assert_eq!(
        groups(&view),
        [("acme.example.com", EmailCorrespondentGroup::TwoWay)]
    );
    assert_eq!(view.domains[0].people.len(), 1);
    assert_eq!(view.domains[0].people[0].email, "pat@acme.example.com");
    assert_eq!(
        view.domains[0].people[0].name.as_deref(),
        Some("Pat Example")
    );
    assert_eq!(view.domains[0].last_interaction, at(5));
}

#[test]
fn bulk_inbound_only_domains_become_automated() {
    let newsletter = Uuid::now_v7();
    let partner = Uuid::now_v7();
    let facts = vec![
        received("editor@news.example.com", 6, newsletter),
        received("ceo@partner.example.com", 5, partner),
        sent("ceo@partner.example.com", 3),
        received("sam@prospect.example.com", 4, Uuid::now_v7()),
    ];
    let scan = CorrespondentScan {
        facts: facts.clone(),
        internal_domains: vec![],
        own_addresses: vec![],
        blocked_domains: vec![],
    };
    let drafts = group_correspondents(scan, "me@ourco.example.com");
    let checks = bulk_candidates(&drafts);
    assert_eq!(checks.len(), 2, "only inbound-only domains are checked");
    assert_eq!(checks[0], newsletter, "newest first");

    let view = rank(facts, &HashSet::from([newsletter, partner]));
    assert_eq!(
        groups(&view),
        [
            ("partner.example.com", EmailCorrespondentGroup::TwoWay),
            ("prospect.example.com", EmailCorrespondentGroup::TheyWrote),
            ("news.example.com", EmailCorrespondentGroup::Automated),
        ],
        "a bulk header on a two-way domain's mail keeps it two-way"
    );
}

#[test]
fn bulk_checks_are_capped_to_the_newest_inbound_only_domains() {
    let facts: Vec<CorrespondentFact> = (0..CORRESPONDENT_BULK_CHECKS + 10)
        .map(|n| {
            received(
                &format!("sam@d{n}.example.com"),
                1 + u32::try_from(n % 28).unwrap(),
                Uuid::now_v7(),
            )
        })
        .collect();
    let scan = CorrespondentScan {
        facts,
        internal_domains: vec![],
        own_addresses: vec![],
        blocked_domains: vec![],
    };
    assert_eq!(
        bulk_candidates(&group_correspondents(scan, "me@ourco.example.com")).len(),
        CORRESPONDENT_BULK_CHECKS
    );
}

#[test]
fn ranks_newest_first_within_a_group_and_caps_domains() {
    let facts: Vec<CorrespondentFact> = (0..CORRESPONDENT_DOMAINS + 5)
        .map(|n| {
            sent(
                &format!("kim@d{n:02}.example.com"),
                1 + u32::try_from(n % 28).unwrap(),
            )
        })
        .chain([
            sent("alice@acme.example.com", 2),
            received("bob@acme.example.com", 2, Uuid::now_v7()),
        ])
        .collect();
    let view = rank(facts, &HashSet::new());
    assert_eq!(view.domains.len(), CORRESPONDENT_DOMAINS);
    assert_eq!(view.total_domains as usize, CORRESPONDENT_DOMAINS + 6);
    assert_eq!(view.domains[0].domain, "acme.example.com", "two-way first");
    assert!(
        view.domains[1..]
            .windows(2)
            .all(|pair| pair[0].last_interaction >= pair[1].last_interaction)
    );
}

#[test]
fn lists_people_before_automated_addresses_newest_first_and_caps_them() {
    let facts: Vec<CorrespondentFact> = (0..CORRESPONDENT_PEOPLE_PER_DOMAIN + 3)
        .map(|n| {
            sent(
                &format!("p{n:02}@acme.example.com"),
                1 + u32::try_from(n).unwrap(),
            )
        })
        .chain([received("noreply@acme.example.com", 28, Uuid::now_v7())])
        .chain([CorrespondentFact {
            name: Some("Ana Example".into()),
            ..received("ana@acme.example.com", 27, Uuid::now_v7())
        }])
        .collect();
    let view = rank(facts, &HashSet::new());
    let acme = &view.domains[0];
    assert_eq!(acme.group, EmailCorrespondentGroup::TheyWrote);
    assert_eq!(
        acme.total_people as usize,
        CORRESPONDENT_PEOPLE_PER_DOMAIN + 5
    );
    assert_eq!(acme.people.len(), CORRESPONDENT_PEOPLE_PER_DOMAIN);
    assert_eq!(acme.people[0].email, "ana@acme.example.com");
    assert_eq!(acme.people[0].name.as_deref(), Some("Ana Example"));
    assert_eq!(
        acme.last_interaction,
        at(27),
        "automated mail doesn't lift the domain"
    );
    assert!(
        acme.people
            .iter()
            .all(|person| person.email != "noreply@acme.example.com")
    );
}

#[test]
fn internal_domains_name_the_mailbox_and_team_domains_but_no_personal_provider() {
    let scan = CorrespondentScan {
        internal_domains: vec![
            " Team.example.net ".into(),
            PERSONAL.into(),
            "ourco.example.com".into(),
            String::new(),
        ],
        ..Default::default()
    };
    assert_eq!(
        internal_domains(&scan.internal_domains, " Me@OurCo.example.com "),
        ["ourco.example.com", "team.example.net"]
    );
    assert!(internal_domains(&[], &format!("me@{PERSONAL}")).is_empty());
}

#[test]
fn the_view_names_the_internal_domains_its_list_left_out() {
    let view = rank(vec![sent("ana@acme.example", 3)], &HashSet::new());
    assert_eq!(view.internal_domains, ["ourco.example.com"]);
}

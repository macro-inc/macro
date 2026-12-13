use std::collections::HashMap;

use properties_types::service::property_value::PropertyValue;
use uuid::Uuid;

use super::plan::{
    FiledPerson, LinkedinPlan, MergedName, MergingContact, RecordValue, RolePlan, SameAddressGroup,
    ValueVisibility, different_companies_block, group_block, group_keep, kept_record_name,
    leaving_people, leaving_person_name, merged_record_names, people_merges_match, plan_linkedin,
    plan_role, plan_values, request_fingerprint, rewrite_sharing_rules, same_address_block,
    same_address_groups,
};
use super::*;
use crate::email_rules::{
    EMAIL_RULE_SCHEMA_VERSION, EmailInclusionRule, EmailRuleSet, MAX_EMAIL_INCLUSION_RULES,
};

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn targets(survivor: u128, sources: &[u128]) -> MergeTargets {
    MergeTargets::new(
        MergeRecordType::Company,
        id(survivor),
        sources.iter().copied().map(id),
    )
    .unwrap()
}

fn value(record: u128, property: u128, visibility: ValueVisibility, value: f64) -> RecordValue {
    RecordValue {
        record_id: id(record),
        property_id: id(property),
        property_name: format!("Property {property}"),
        visibility,
        value: PropertyValue::Num(value),
    }
}

#[test]
fn targets_refuse_an_empty_merge_a_self_merge_and_too_many_sources() {
    assert!(matches!(
        MergeTargets::new(MergeRecordType::Company, id(1), []),
        Err(MergeError::Invalid(_))
    ));
    assert!(matches!(
        MergeTargets::new(MergeRecordType::Company, id(1), [id(1), id(2)]),
        Err(MergeError::Invalid(_))
    ));
    assert!(matches!(
        MergeTargets::new(MergeRecordType::Company, id(1), (2..=12).map(id)),
        Err(MergeError::Invalid(_))
    ));

    let targets =
        MergeTargets::new(MergeRecordType::Company, id(9), [id(3), id(2), id(3)]).unwrap();
    assert_eq!(targets.sources(), &[id(2), id(3)]);
    assert_eq!(targets.all_sorted(), vec![id(2), id(3), id(9)]);
}

#[test]
fn the_survivors_value_wins_and_only_team_visible_differences_are_shown() {
    let plan = plan_values(
        &targets(1, &[2, 3]),
        &[
            value(1, 10, ValueVisibility::Team, 5.0),
            value(2, 10, ValueVisibility::Team, 7.0),
            value(3, 10, ValueVisibility::Team, 5.0),
            value(2, 11, ValueVisibility::Team, 1.0),
            value(1, 12, ValueVisibility::Private, 3.0),
            value(2, 12, ValueVisibility::Private, 4.0),
        ],
    );

    assert_eq!(plan.moved, vec![(id(2), id(11))]);
    assert_eq!(
        plan.dropped
            .iter()
            .map(|dropped| (dropped.record_id, dropped.property_id, dropped.visibility))
            .collect::<Vec<_>>(),
        vec![
            (id(2), id(10), ValueVisibility::Team),
            (id(2), id(12), ValueVisibility::Private),
        ]
    );
    assert_eq!(plan.conflicts.len(), 1);
    assert_eq!(plan.conflicts[0].property_id, id(10));
    assert_eq!(plan.conflicts[0].kept, PropertyValue::Num(5.0));
    assert_eq!(plan.conflicts[0].dropped.len(), 1);
    assert_eq!(plan.conflicts[0].dropped[0].record_id, id(2));
}

#[test]
fn without_a_survivor_value_the_first_source_by_id_gives_it() {
    let plan = plan_values(
        &targets(1, &[3, 2]),
        &[
            value(3, 10, ValueVisibility::Team, 9.0),
            value(2, 10, ValueVisibility::Team, 8.0),
        ],
    );
    assert_eq!(plan.moved, vec![(id(2), id(10))]);
    assert_eq!(plan.conflicts[0].kept, PropertyValue::Num(8.0));
    assert_eq!(plan.conflicts[0].dropped[0].record_id, id(3));
}

fn rules(include: Vec<EmailInclusionRule>) -> EmailRuleSet {
    EmailRuleSet {
        schema_version: EMAIL_RULE_SCHEMA_VERSION,
        include,
    }
}

fn company(n: u128) -> EmailInclusionRule {
    EmailInclusionRule::Company { company_id: id(n) }
}

fn domain(name: &str) -> EmailInclusionRule {
    EmailInclusionRule::Domain {
        domain: name.into(),
    }
}

#[test]
fn keeping_a_rule_names_the_merged_companys_domains_and_never_the_survivor() {
    let merged = HashMap::from([(id(2), vec!["b.example.com".into(), "a.example.org".into()])]);
    let rewritten = rewrite_sharing_rules(
        &rules(vec![company(2), domain("a.example.org"), company(7)]),
        MergeRecordType::Company,
        &merged,
        SharingRulesChoice::Keep,
    )
    .unwrap()
    .unwrap();

    let mut expected = vec![domain("a.example.org"), domain("b.example.com"), company(7)];
    expected.sort();
    assert_eq!(rewritten.include, expected);
    assert!(!rewritten.include.contains(&company(1)));
}

#[test]
fn stopping_removes_the_rule_and_untouched_rule_sets_are_left_alone() {
    let merged = HashMap::from([(id(2), vec!["b.example.com".into()])]);
    let rewritten = rewrite_sharing_rules(
        &rules(vec![company(2), company(7)]),
        MergeRecordType::Company,
        &merged,
        SharingRulesChoice::Stop,
    )
    .unwrap()
    .unwrap();
    assert_eq!(rewritten.include, vec![company(7)]);

    assert_eq!(
        rewrite_sharing_rules(
            &rules(vec![company(7)]),
            MergeRecordType::Company,
            &merged,
            SharingRulesChoice::Keep,
        )
        .unwrap(),
        None
    );
}

#[test]
fn keeping_a_rule_over_the_limit_is_refused_and_stopping_still_works() {
    let mut include: Vec<_> = (0..MAX_EMAIL_INCLUSION_RULES - 1)
        .map(|n| domain(&format!("d{n}.example.com")))
        .collect();
    include.push(company(2));
    let merged = HashMap::from([(id(2), vec!["x.example.com".into(), "y.example.com".into()])]);

    assert!(matches!(
        rewrite_sharing_rules(
            &rules(include.clone()),
            MergeRecordType::Company,
            &merged,
            SharingRulesChoice::Keep
        ),
        Err(MergeError::SharingRulesTooLarge)
    ));
    let stopped = rewrite_sharing_rules(
        &rules(include),
        MergeRecordType::Company,
        &merged,
        SharingRulesChoice::Stop,
    )
    .unwrap()
    .unwrap();
    assert_eq!(stopped.include.len(), MAX_EMAIL_INCLUSION_RULES - 1);
}

#[test]
fn people_sharing_an_address_across_records_block_the_merge_archived_ones_too() {
    let person = |contact: u128, record: u128, archived: bool, addresses: &[&str]| FiledPerson {
        contact_id: id(contact),
        name: Some(format!("Person {contact}")),
        record_id: id(record),
        archived,
        addresses: addresses
            .iter()
            .map(|address| address.to_string())
            .collect(),
    };

    assert_eq!(
        same_address_block(&[
            person(20, 1, false, &["pat@a.example.com"]),
            person(21, 1, false, &["pat@a.example.com"]),
            person(22, 2, false, &["sam@b.example.com"]),
        ]),
        None,
        "two people under one record were already there; the merge adds none"
    );

    let Some(MergeBlock::SameAddressPeople { people }) = same_address_block(&[
        person(20, 1, false, &["pat@a.example.com", "p@a.example.com"]),
        person(22, 2, true, &["pat@a.example.com"]),
    ]) else {
        panic!("expected a block");
    };
    assert_eq!(
        people
            .iter()
            .map(|person| (person.contact_id, person.archived))
            .collect::<Vec<_>>(),
        vec![(id(20), false), (id(22), true)]
    );
    assert!(
        people
            .iter()
            .all(|person| person.address == "pat@a.example.com")
    );
}

/// A consumer provider; no reserved example domain is one.
const PERSONAL_DOMAIN: &str = "gmail.com";

fn merging(n: u128, company: Option<u128>, addresses: &[&str]) -> MergingContact {
    MergingContact {
        contact_id: id(n),
        name: Some(format!("Person {n}")),
        company: company.map(|company| (id(company), format!("Company {company}"))),
        company_domains: Vec::new(),
        addresses: addresses
            .iter()
            .map(|address| address.to_string())
            .collect(),
        linkedin_url: None,
        role: None,
    }
}

#[test]
fn people_merged_from_other_companies_leave_them_for_the_company_kept() {
    let survivor = merging(1, Some(10), &["pat@a.example.com"]);
    let personal = format!("pat@{PERSONAL_DOMAIN}");
    let sources = [
        merging(2, Some(10), &["pat.r@a.example.com"]),
        merging(3, None, &["pat@c.example.com"]),
        merging(4, Some(11), &["pat@b.example.com"]),
        merging(5, Some(12), &[]),
        merging(6, Some(11), &[personal.as_str()]),
    ];

    assert_eq!(
        different_companies_block(&survivor, &sources),
        None,
        "a work address joins the person kept as a further one"
    );
    assert_eq!(
        leaving_people(&survivor, &sources)
            .iter()
            .map(|person| (
                person.contact_id,
                person.company_id,
                person.company_name.as_str()
            ))
            .collect::<Vec<_>>(),
        vec![
            (id(4), id(11), "Company 11"),
            (id(5), id(12), "Company 12"),
            (id(6), id(11), "Company 11"),
        ],
        "the same company, or none, isn't left"
    );
    assert_eq!(
        leaving_people(&merging(1, None, &[]), &sources)
            .iter()
            .map(|person| person.contact_id)
            .collect::<Vec<_>>(),
        vec![id(2), id(4), id(5), id(6)],
    );
}

#[test]
fn a_person_kept_under_a_company_never_takes_a_leaving_work_address_as_primary() {
    let personal = format!("pat@{PERSONAL_DOMAIN}");
    let blocked =
        |survivor: &MergingContact, sources: &[MergingContact]| match different_companies_block(
            survivor, sources,
        ) {
            Some(MergeBlock::DifferentCompanies { people }) => {
                people.iter().map(|person| person.contact_id).collect()
            }
            _ => Vec::new(),
        };

    let without_address = merging(1, Some(10), &[]);
    assert_eq!(
        blocked(
            &without_address,
            &[
                merging(2, Some(11), &[personal.as_str(), "pat@b.example.com"]),
                merging(3, Some(12), &[]),
                merging(4, Some(11), &[personal.as_str()]),
                merging(5, Some(10), &["pat@a.example.com"]),
            ],
        ),
        vec![id(2)],
        "with no address of their own, they would take the work one as primary"
    );

    let sharing = merging(1, Some(10), &["pat@b.example.com", "pat@a.example.com"]);
    let mut on_their_domain = merging(2, Some(11), &["pat@b.example.com"]);
    on_their_domain.company_domains = vec!["b.example.com".into()];
    assert_eq!(
        blocked(
            &sharing,
            &[
                on_their_domain,
                merging(3, Some(12), &["pat@a.example.com"]),
                merging(4, Some(13), &["pat@d.example.com", "pat@b.example.com"]),
            ],
        ),
        vec![id(2), id(4)],
        "sharing their primary with someone sync finds by it: as their primary on their company's domain, or a further one"
    );
    assert_eq!(
        blocked(&sharing, &[merging(2, Some(11), &["pat@b.example.com"])]),
        Vec::<Uuid>::new(),
        "two primaries on a third company's domain: sync files that address the same way after the merge"
    );
    assert_eq!(
        blocked(
            &merging(1, Some(10), &[]),
            &[merging(
                2,
                Some(11),
                &["pat@mail.test", "pat@lists.example"]
            )]
        ),
        Vec::<Uuid>::new(),
        "sync never files a generic provider's address"
    );

    assert_eq!(
        blocked(
            &merging(1, None, &[]),
            &[merging(2, Some(11), &["pat@b.example.com"])]
        ),
        Vec::<Uuid>::new(),
        "without a company, the person kept keeps the address they take"
    );

    let mut on_own_domain = merging(1, Some(10), &["pat@a.example.com"]);
    on_own_domain.company_domains = vec!["a.example.com".into()];
    assert_eq!(
        blocked(
            &on_own_domain,
            &[merging(2, Some(11), &["pat@a.example.com"])]
        ),
        Vec::<Uuid>::new(),
        "an address on their own company's domain is filed under it"
    );
    on_own_domain.addresses.clear();
    assert_eq!(
        blocked(
            &on_own_domain,
            &[
                merging(2, Some(11), &["pat@a.example.com"]),
                merging(3, Some(12), &["pat@a.example.com", "pat@c.example.com"]),
            ],
        ),
        vec![id(3)],
        "any other work address could still become their primary one"
    );
}

#[test]
fn keeping_a_rule_naming_a_merged_contact_names_its_addresses() {
    let merged: HashMap<Uuid, Vec<String>> = HashMap::from([(
        id(2),
        vec![
            "pat@home.example.com".to_string(),
            "pat@a.example.com".to_string(),
        ],
    )]);
    let before = rules(vec![EmailInclusionRule::Contact { contact_id: id(2) }]);

    let kept = rewrite_sharing_rules(
        &before,
        MergeRecordType::Contact,
        &merged,
        SharingRulesChoice::Keep,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        kept.include,
        vec![
            EmailInclusionRule::Address {
                address: "pat@a.example.com".into()
            },
            EmailInclusionRule::Address {
                address: "pat@home.example.com".into()
            },
        ]
    );
    let stopped = rewrite_sharing_rules(
        &before,
        MergeRecordType::Contact,
        &merged,
        SharingRulesChoice::Stop,
    )
    .unwrap()
    .unwrap();
    assert!(stopped.include.is_empty());
}

#[test]
fn a_request_key_fingerprints_the_whole_command() {
    let a = targets(1, &[2]);
    let b = targets(1, &[3]);
    let keep = SharingRulesChoice::Keep;
    assert_eq!(
        request_fingerprint(&a, "r1", keep, &[]),
        request_fingerprint(&a, "r1", keep, &[])
    );
    assert_ne!(
        request_fingerprint(&a, "r1", keep, &[]),
        request_fingerprint(&a, "r1", SharingRulesChoice::Stop, &[])
    );
    assert_ne!(
        request_fingerprint(&a, "r1", keep, &[]),
        request_fingerprint(&b, "r1", keep, &[])
    );

    // People merges count, in any order, and so does each one's choice.
    let people = |survivor: u128, source: u128, sharing_rules| PeopleMergeChoice {
        targets: MergeTargets::new(MergeRecordType::Contact, id(survivor), [id(source)]).unwrap(),
        sharing_rules,
    };
    let both = [people(10, 11, keep), people(20, 21, keep)];
    let reversed = [people(20, 21, keep), people(10, 11, keep)];
    assert_ne!(
        request_fingerprint(&a, "r1", keep, &[]),
        request_fingerprint(&a, "r1", keep, &both)
    );
    assert_eq!(
        request_fingerprint(&a, "r1", keep, &both),
        request_fingerprint(&a, "r1", keep, &reversed)
    );
    assert_ne!(
        request_fingerprint(&a, "r1", keep, &both),
        request_fingerprint(
            &a,
            "r1",
            keep,
            &[
                people(10, 11, keep),
                people(20, 21, SharingRulesChoice::Stop)
            ]
        )
    );
    assert_ne!(
        request_fingerprint(&a, "r1", keep, &both),
        request_fingerprint(
            &a,
            "r1",
            keep,
            &[people(11, 10, keep), people(20, 21, keep)]
        ),
        "keeping someone else is another merge"
    );
}

/// A merge's fingerprint before people merges existed, for a company merge
/// of 1 into 2 at revision r1 keeping sharing: a request from an older
/// client must still match the merge it committed.
#[test]
fn a_command_without_people_fingerprints_as_it_always_has() {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    digest.update("company");
    digest.update(id(1).as_bytes());
    digest.update(id(2).as_bytes());
    digest.update("r1".as_bytes());
    digest.update("keep");
    assert_eq!(
        request_fingerprint(&targets(1, &[2]), "r1", SharingRulesChoice::Keep, &[]),
        format!("{:x}", digest.finalize())
    );
}

fn filed(contact: u128, record: u128, addresses: &[&str]) -> FiledPerson {
    FiledPerson {
        contact_id: id(contact),
        name: Some(format!("Person {contact}")),
        record_id: id(record),
        archived: false,
        addresses: addresses
            .iter()
            .map(|address| address.to_string())
            .collect(),
    }
}

fn group_ids(groups: &[SameAddressGroup]) -> Vec<Vec<Uuid>> {
    groups.iter().map(SameAddressGroup::contact_ids).collect()
}

#[test]
fn people_sharing_an_address_across_companies_form_one_group_each() {
    let groups = same_address_groups(&[
        filed(10, 1, &["pat@a.example.com"]),
        filed(11, 2, &["pat@a.example.com"]),
        // Shares only with someone under their own company: no group.
        filed(12, 1, &["sam@a.example.com"]),
        filed(13, 1, &["sam@a.example.com"]),
        // Linked through a person holding two addresses.
        filed(20, 1, &["lee@a.example.com"]),
        filed(21, 2, &["lee@a.example.com", "lee@b.example.com"]),
        filed(22, 3, &["lee@b.example.com"]),
        filed(30, 2, &["alone@b.example.com"]),
    ]);
    assert_eq!(
        group_ids(&groups),
        vec![vec![id(10), id(11)], vec![id(20), id(21), id(22)]]
    );
    assert_eq!(groups[0].addresses, vec!["pat@a.example.com"]);
    assert_eq!(
        groups[1].addresses,
        vec!["lee@a.example.com", "lee@b.example.com"]
    );
    assert_eq!(
        groups[1].domains().collect::<Vec<_>>(),
        vec![
            "a.example.com",
            "a.example.com",
            "b.example.com",
            "b.example.com"
        ]
    );
}

#[test]
fn a_group_keeps_the_chosen_person_else_the_one_under_the_company_that_stays() {
    let mut archived = filed(12, 1, &["pat@a.example.com"]);
    archived.archived = true;
    let group = same_address_groups(&[
        filed(10, 3, &["pat@a.example.com"]),
        filed(11, 2, &["pat@a.example.com"]),
        archived,
        filed(13, 1, &["pat@a.example.com"]),
    ])
    .remove(0);
    let order = [id(1), id(2), id(3)];
    assert_eq!(
        group_keep(&group, &order, &[]),
        id(13),
        "not the archived one"
    );
    assert_eq!(group_keep(&group, &[id(2), id(3)], &[]), id(11));
    assert_eq!(group_keep(&group, &order, &[id(10)]), id(10));
    assert_eq!(
        group_keep(&group, &order, &[id(99)]),
        id(13),
        "someone outside the group chooses nothing"
    );
}

#[test]
fn a_group_with_an_archived_person_or_too_many_people_is_blocked() {
    let mut archived = filed(11, 2, &["pat@a.example.com"]);
    archived.archived = true;
    let group = same_address_groups(&[filed(10, 1, &["pat@a.example.com"]), archived]).remove(0);
    assert_eq!(
        group_block(&group),
        Some(PeopleGroupBlock::ArchivedPeople {
            contact_ids: vec![id(11)]
        })
    );

    let people: Vec<FiledPerson> = (0..12)
        .map(|n| filed(100 + n, 1 + n % 2, &["pat@a.example.com"]))
        .collect();
    let crowded = same_address_groups(&people).remove(0);
    assert_eq!(
        group_block(&crowded),
        Some(PeopleGroupBlock::TooManyPeople {
            people: 12,
            max: 11
        })
    );
    assert_eq!(
        group_block(&same_address_groups(&people[..11]).remove(0)),
        None
    );
}

#[test]
fn merged_records_with_one_name_are_told_apart_by_their_own_detail() {
    let person = |n: u128, name: &'static str, details: &[&'static str]| MergedName {
        id: id(n),
        name,
        details: details.to_vec(),
    };
    let names = merged_record_names(
        &person(1, "Robin Okafor", &["robin@a.example.com", "Harbor B"]),
        &[
            person(2, "robin okafor ", &["robin@a.example.com", "Harbor C"]),
            person(3, "Robin Okafor", &["okafor@a.example.com", "Harbor C"]),
            person(4, "Pat Lind", &["pat@a.example.com"]),
            person(5, "Lee Park", &["lee@a.example.com"]),
            person(6, "Lee Park", &["lee@a.example.com"]),
        ],
    );
    assert_eq!(
        names,
        vec![
            (id(2), "robin okafor ".to_owned()),
            (id(3), "Robin Okafor (okafor@a.example.com)".to_owned()),
            (id(4), "Pat Lind".to_owned()),
            (id(5), "Lee Park".to_owned()),
            (id(6), "Lee Park".to_owned()),
        ],
        "the first detail no namesake shares; a name of its own, or nothing to tell apart, stays bare"
    );
    assert_eq!(
        merged_record_names(
            &person(1, "Sam Reed", &["sam@a.example.com", "Harbor B"]),
            &[person(2, "Sam Reed", &["reed@a.example.com", "Harbor B"])],
        ),
        vec![(id(2), "Sam Reed (reed@a.example.com)".to_owned())],
        "the kept record is \"this\" in the entry, so its name counts as taken"
    );
}

#[test]
fn the_kept_record_is_told_apart_from_namesakes_merged_into_it() {
    let person = |n: u128, name: &'static str, details: &[&'static str]| MergedName {
        id: id(n),
        name,
        details: details.to_vec(),
    };
    let kept = person(1, "Robin Okafor", &["robin@a.example.com", "Harbor B"]);
    assert_eq!(
        kept_record_name(
            &kept,
            &[
                person(2, "robin okafor ", &["robin@a.example.com", "Harbor C"]),
                person(3, "Pat Lind", &["pat@a.example.com"]),
            ],
        ),
        "Robin Okafor (Harbor B)",
        "its first detail that no namesake shares"
    );
    assert_eq!(
        kept_record_name(&kept, &[person(3, "Pat Lind", &["pat@a.example.com"])]),
        "Robin Okafor",
        "a name of its own stays bare"
    );
    assert_eq!(
        kept_record_name(
            &kept,
            &[person(
                2,
                "Robin Okafor",
                &["robin@a.example.com", "Harbor B"]
            )],
        ),
        "Robin Okafor",
        "nothing of its own to tell it apart"
    );
}

#[test]
fn a_leaving_person_is_never_told_apart_by_the_company_they_leave() {
    let person = |n: u128, name: &'static str, details: &[&'static str]| MergedName {
        id: id(n),
        name,
        details: details.to_vec(),
    };
    let kept = person(1, "Lee Park", &["lee@a.example.com", "Harbor B"]);
    assert_eq!(
        leaving_person_name(
            &person(2, "Lee Park", &["Harbor C"]),
            "Harbor C",
            &kept,
            &[person(2, "Lee Park", &["Harbor C"])],
        ),
        "Lee Park",
        "the line names the company already"
    );
    let leaving = person(2, "Lee Park", &["park@a.example.com", "Harbor C"]);
    assert_eq!(
        leaving_person_name(&leaving, "Harbor C", &kept, std::slice::from_ref(&leaving)),
        "Lee Park (park@a.example.com)",
        "an address of their own still tells them apart"
    );
    let shared = person(2, "Lee Park", &["lee@a.example.com", "Harbor C"]);
    assert_eq!(
        leaving_person_name(&shared, "Harbor C", &kept, std::slice::from_ref(&shared)),
        "Lee Park",
        "an address the kept person shares tells nothing apart"
    );
}

#[test]
fn a_record_needing_no_label_is_sent_without_one() {
    let record = |label: Option<&str>| {
        serde_json::to_value(MergedRecord {
            id: id(1),
            name: "Robin Okafor".to_string(),
            label: label.map(str::to_string),
        })
        .unwrap()
    };
    assert!(
        record(None).get("label").is_none(),
        "the preview, and its revision, stay as before for records without namesakes"
    );
    assert_eq!(
        record(Some("Robin Okafor (robin@a.example.com)"))["label"],
        "Robin Okafor (robin@a.example.com)"
    );
}

#[test]
fn a_commit_must_name_each_group_once() {
    let groups = same_address_groups(&[
        filed(10, 1, &["pat@a.example.com"]),
        filed(11, 2, &["pat@a.example.com"]),
        filed(20, 1, &["lee@a.example.com"]),
        filed(21, 2, &["lee@a.example.com"]),
    ]);
    let merge = |survivor: u128, sources: &[u128]| PeopleMergeChoice {
        targets: MergeTargets::new(
            MergeRecordType::Contact,
            id(survivor),
            sources.iter().copied().map(id),
        )
        .unwrap(),
        sharing_rules: SharingRulesChoice::Keep,
    };
    assert!(people_merges_match(
        &groups,
        &[merge(21, &[20]), merge(10, &[11])]
    ));
    assert!(
        !people_merges_match(&groups, &[merge(10, &[11])]),
        "one missing"
    );
    assert!(!people_merges_match(
        &groups,
        &[merge(10, &[20]), merge(11, &[21])]
    ));
    assert!(!people_merges_match(
        &groups,
        &[merge(10, &[11]), merge(20, &[21, 30])]
    ));
    let company = PeopleMergeChoice {
        targets: targets(10, &[11]),
        sharing_rules: SharingRulesChoice::Keep,
    };
    assert!(!people_merges_match(&groups, &[company, merge(20, &[21])]));
}

mod service {
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};

    use bot_id::BotId;
    use entity_access_core::models::{
        BotReceiptScope, Entity, EntityAccessReceipt, EntityPermission, EntityType, MemberTeamRole,
        TeamRole,
    };
    use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
    use uuid::Uuid;

    use super::super::service::{
        ChangedEntityProperty, MergeCommitted, MergeEffects, MergeGate, MergeNotices,
        MergePipelineAccess, MergeReferenceAccess, RecordMergeRepository, RecordMergeService,
        RecordMerges, SharingOwner,
    };
    use super::super::*;
    use crate::auth::{CrmMemberAccess, CrmTeamReceipt};
    use crate::model::CrmError;
    use properties_types::EntityType as PropertyEntityType;

    const USER: &str = "macro|merger@example.com";

    #[derive(Default)]
    struct Repo {
        calls: Mutex<Vec<&'static str>>,
        replayed: bool,
        preview: Option<MergePreview>,
        sharing_owners: Vec<SharingOwner>,
    }

    impl CrmMemberAccess for Arc<Repo> {
        async fn member_has_crm_access(&self, _: Uuid, user: &str) -> Result<bool, CrmError> {
            Ok(user == USER)
        }
    }

    fn outcome() -> MergeOutcome {
        MergeOutcome {
            merge_id: Uuid::from_u128(9),
            record_type: MergeRecordType::Company,
            survivor_id: Uuid::from_u128(1),
            merged_ids: vec![Uuid::from_u128(2)],
            committed_at: chrono::DateTime::UNIX_EPOCH,
            people_merges: Vec::new(),
        }
    }

    fn owner(user_id: &str, record_type: MergeRecordType) -> SharingOwner {
        SharingOwner {
            user_id: user_id.into(),
            record_type,
        }
    }

    impl RecordMergeRepository for Arc<Repo> {
        async fn preview(
            &self,
            _: &MergeScope,
            _: &MergeTargets,
            _: &[Uuid],
        ) -> Result<MergePreview, MergeError> {
            self.calls.lock().unwrap().push("preview");
            self.preview.clone().ok_or(MergeError::RecordUnavailable)
        }

        async fn commit(
            &self,
            scope: &MergeScope,
            _: &MergeCommand,
        ) -> Result<MergeCommitted, MergeError> {
            assert_eq!(scope.actor.as_ref(), USER);
            self.calls.lock().unwrap().push("commit");
            Ok(MergeCommitted {
                outcome: outcome(),
                replayed: self.replayed,
                changed_properties: vec![ChangedEntityProperty {
                    entity_property_id: Uuid::from_u128(5),
                    entity_id: "task".into(),
                    entity_type: properties_types::EntityType::Document,
                    property_definition_id: Uuid::from_u128(6),
                    value: None,
                    previous_value: None,
                    updated_at: chrono::DateTime::UNIX_EPOCH,
                }],
                sharing_owners: self.sharing_owners.clone(),
            })
        }
    }

    /// The rollout as read: on, off, or unreadable (`None`).
    #[derive(Debug)]
    struct Gate(Option<bool>);

    #[async_trait::async_trait]
    impl MergeGate for Gate {
        async fn enabled_for(&self, _: MacroUserIdStr<'_>) -> Result<bool, MergeError> {
            self.0.ok_or(MergeError::AvailabilityUnknown)
        }
    }

    struct Pipelines(HashSet<Uuid>);

    #[async_trait::async_trait]
    impl MergePipelineAccess for Pipelines {
        async fn readable(
            &self,
            user: &MacroUserIdStr<'static>,
            pipelines: &[Uuid],
        ) -> Result<HashSet<Uuid>, MergeError> {
            assert_eq!(user.as_ref(), USER);
            Ok(pipelines
                .iter()
                .copied()
                .filter(|pipeline| self.0.contains(pipeline))
                .collect())
        }
    }

    #[derive(Default)]
    struct Notices(Mutex<Vec<(Uuid, Uuid, Vec<SharingOwner>)>>);

    #[async_trait::async_trait]
    impl MergeNotices for Notices {
        async fn sharing_rules_changed(
            &self,
            team_id: Uuid,
            merge_id: Uuid,
            owners: &[SharingOwner],
        ) {
            self.0
                .lock()
                .unwrap()
                .push((team_id, merge_id, owners.to_vec()));
        }
    }

    struct Entities(HashSet<String>);

    #[async_trait::async_trait]
    impl MergeReferenceAccess for Entities {
        async fn readable(
            &self,
            user: &MacroUserIdStr<'static>,
            entities: &[(PropertyEntityType, String)],
        ) -> Result<HashSet<(PropertyEntityType, String)>, MergeError> {
            assert_eq!(user.as_ref(), USER);
            Ok(entities
                .iter()
                .filter(|(_, id)| self.0.contains(id))
                .cloned()
                .collect())
        }
    }

    #[derive(Default)]
    struct Effects(Mutex<usize>);

    impl MergeEffects for Effects {
        fn properties_changed(&self, changes: &[ChangedEntityProperty]) {
            *self.0.lock().unwrap() += changes.len();
        }
    }

    fn receipt(role: TeamRole) -> CrmTeamReceipt<MemberTeamRole> {
        CrmTeamReceipt::from_team_receipt(
            EntityAccessReceipt::<MemberTeamRole>::try_new_authenticated_user(
                MacroUserIdStr::parse_from_str(USER).unwrap().into_owned(),
                Entity {
                    entity_id: Uuid::now_v7().to_string(),
                    entity_type: EntityType::Team,
                },
                EntityPermission::TeamRole { role },
            )
            .unwrap(),
        )
        .unwrap()
    }

    fn command() -> MergeCommand {
        MergeCommand {
            targets: MergeTargets::new(
                MergeRecordType::Company,
                Uuid::from_u128(1),
                [Uuid::from_u128(2)],
            )
            .unwrap(),
            revision: "r".into(),
            request_key: Uuid::from_u128(3),
            sharing_rules: SharingRulesChoice::Keep,
            people: Vec::new(),
        }
    }

    fn service(
        repo: &Arc<Repo>,
        enabled: bool,
        effects: &Arc<Effects>,
    ) -> RecordMergeService<Arc<Repo>> {
        RecordMergeService::new(repo.clone())
            .with_gate(Arc::new(Gate(Some(enabled))))
            .with_effects(effects.clone())
    }

    #[tokio::test]
    async fn only_admins_with_the_flag_reach_the_repository() {
        let repo = Arc::new(Repo::default());
        let effects = Arc::new(Effects::default());

        let off = service(&repo, false, &effects);
        assert!(matches!(
            off.commit(&receipt(TeamRole::Admin), &command()).await,
            Err(MergeError::Unavailable)
        ));
        let ungated = RecordMergeService::new(repo.clone());
        assert!(matches!(
            ungated.commit(&receipt(TeamRole::Owner), &command()).await,
            Err(MergeError::Unavailable)
        ));

        let on = service(&repo, true, &effects);
        assert!(matches!(
            on.commit(&receipt(TeamRole::Member), &command()).await,
            Err(MergeError::PermissionRequired)
        ));
        let team_bot = CrmTeamReceipt::from_team_receipt(
            EntityAccessReceipt::try_new_bot(
                BotId::new_from_uuid(Uuid::from_u128(123)).into_storage_id(),
                BotReceiptScope::Team {
                    team_id: Uuid::from_u128(4),
                },
                Entity {
                    entity_id: Uuid::from_u128(4).to_string(),
                    entity_type: EntityType::Team,
                },
                EntityPermission::TeamRole {
                    role: TeamRole::Admin,
                },
            )
            .unwrap(),
        )
        .unwrap();
        assert!(matches!(
            on.commit(&team_bot, &command()).await,
            Err(MergeError::PermissionRequired)
        ));
        assert!(
            repo.calls.lock().unwrap().is_empty(),
            "refusals never reach storage"
        );

        assert_eq!(
            on.commit(&receipt(TeamRole::Admin), &command())
                .await
                .unwrap(),
            outcome()
        );
        assert_eq!(
            *effects.0.lock().unwrap(),
            1,
            "a commit publishes what it changed"
        );
    }

    #[tokio::test]
    async fn an_unreadable_rollout_asks_to_try_again_instead_of_reading_as_off() {
        let repo = Arc::new(Repo::default());
        let effects = Arc::new(Effects::default());
        let unknown = RecordMergeService::new(repo.clone())
            .with_gate(Arc::new(Gate(None)))
            .with_effects(effects.clone());
        let targets = command().targets;

        assert!(matches!(
            unknown
                .preview(&receipt(TeamRole::Admin), &targets, &[])
                .await,
            Err(MergeError::AvailabilityUnknown)
        ));
        assert!(matches!(
            unknown.commit(&receipt(TeamRole::Admin), &command()).await,
            Err(MergeError::AvailabilityUnknown)
        ));
        assert!(matches!(
            service(&repo, false, &effects)
                .preview(&receipt(TeamRole::Admin), &targets, &[])
                .await,
            Err(MergeError::Unavailable)
        ));
        assert!(
            repo.calls.lock().unwrap().is_empty(),
            "nothing is reviewed or merged while the rollout is unknown"
        );
    }

    #[tokio::test]
    async fn an_exact_retry_publishes_nothing() {
        let repo = Arc::new(Repo {
            replayed: true,
            ..Repo::default()
        });
        let effects = Arc::new(Effects::default());
        service(&repo, true, &effects)
            .commit(&receipt(TeamRole::Owner), &command())
            .await
            .unwrap();
        assert_eq!(*effects.0.lock().unwrap(), 0);
    }

    fn reviewed(open: Uuid, hidden: Uuid) -> MergePreview {
        let shared = |pipeline_id, name: &str| SharedPipeline {
            pipeline_id,
            name: name.into(),
            entries_after: 2,
        };
        MergePreview {
            revision: "r".into(),
            record_type: MergeRecordType::Company,
            survivor: MergedRecord {
                id: Uuid::from_u128(1),
                name: "Kept".into(),
                label: None,
            },
            sources: vec![MergedRecord {
                id: Uuid::from_u128(2),
                name: "Merged".into(),
                label: None,
            }],
            identifiers: vec!["kept.example.com".into()],
            moves: MergeMoves {
                contacts: 0,
                pipeline_entries: 5,
                references: 0,
                discussion_messages: 0,
            },
            shared_pipelines: vec![shared(open, "Deals"), shared(hidden, "Private deals")],
            conflicts: Vec::new(),
            linkedin_conflict: None,
            role_conflict: None,
            email_sync: MergeEmailSync {
                survivor_syncs: true,
                kept_out: Vec::new(),
            },
            sharing_rules: None,
            leaving_people: Vec::new(),
            blocked: None,
            people_merges: None,
            pipeline_moves: vec![
                PipelineMoves {
                    pipeline_id: open,
                    entries: 2,
                },
                PipelineMoves {
                    pipeline_id: hidden,
                    entries: 3,
                },
            ],
            reference_holders: Vec::new(),
        }
    }

    #[tokio::test]
    async fn a_review_names_and_counts_only_the_pipelines_its_reader_can_open() {
        let [open, hidden] = [Uuid::from_u128(10), Uuid::from_u128(11)];
        let repo = Arc::new(Repo {
            preview: Some(reviewed(open, hidden)),
            ..Repo::default()
        });
        let effects = Arc::new(Effects::default());
        let targets = command().targets;

        let preview = service(&repo, true, &effects)
            .with_pipeline_access(Arc::new(Pipelines(HashSet::from([open]))))
            .preview(&receipt(TeamRole::Admin), &targets, &[])
            .await
            .unwrap();
        assert_eq!(
            preview
                .shared_pipelines
                .iter()
                .map(|shared| shared.pipeline_id)
                .collect::<Vec<_>>(),
            vec![open]
        );
        assert_eq!(preview.moves.pipeline_entries, 2);
        assert_eq!(preview.revision, "r", "the revision still binds them all");

        let unchecked = service(&repo, true, &effects)
            .preview(&receipt(TeamRole::Admin), &targets, &[])
            .await
            .unwrap();
        assert!(unchecked.shared_pipelines.is_empty());
        assert_eq!(unchecked.moves.pipeline_entries, 0);
    }

    #[tokio::test]
    async fn a_review_counts_only_references_its_reader_could_see() {
        let holder = |entity_id: &str, owner: Option<&str>| ReferenceHolder {
            entity_type: PropertyEntityType::Task,
            entity_id: entity_id.into(),
            owner: owner.map(Into::into),
        };
        let mut preview = reviewed(Uuid::from_u128(10), Uuid::from_u128(11));
        preview.moves.references = 5;
        preview.reference_holders = vec![
            holder("shared-task", None),
            holder("private-task", None),
            holder("shared-task", Some("macro|teammate@example.com")),
            holder("shared-task", Some(USER)),
            holder("other-shared-task", None),
        ];
        let repo = Arc::new(Repo {
            preview: Some(preview),
            ..Repo::default()
        });
        let effects = Arc::new(Effects::default());
        let targets = command().targets;

        let counted = service(&repo, true, &effects)
            .with_reference_access(Arc::new(Entities(HashSet::from([
                "shared-task".to_string(),
                "other-shared-task".to_string(),
            ]))))
            .preview(&receipt(TeamRole::Admin), &targets, &[])
            .await
            .unwrap();
        // Not the private task, nor a teammate's personal property.
        assert_eq!(counted.moves.references, 3);
        assert_eq!(counted.revision, "r");

        let unchecked = service(&repo, true, &effects)
            .preview(&receipt(TeamRole::Admin), &targets, &[])
            .await
            .unwrap();
        assert_eq!(unchecked.moves.references, 0);
    }

    #[tokio::test]
    async fn teammates_whose_rules_changed_are_told_once_and_never_on_a_retry() {
        let owners = vec![owner("macro|sharer@example.com", MergeRecordType::Company)];
        let effects = Arc::new(Effects::default());
        for replayed in [false, true] {
            let repo = Arc::new(Repo {
                replayed,
                sharing_owners: owners.clone(),
                ..Repo::default()
            });
            let notices = Arc::new(Notices::default());
            let access = receipt(TeamRole::Admin);
            service(&repo, true, &effects)
                .with_notices(notices.clone())
                .commit(&access, &command())
                .await
                .unwrap();
            let sent = notices.0.lock().unwrap().clone();
            if replayed {
                assert!(sent.is_empty(), "a retry tells no one again");
            } else {
                assert_eq!(
                    sent,
                    vec![(access.team_id(), outcome().merge_id, owners.clone())]
                );
            }
        }
    }

    #[tokio::test]
    async fn a_teammate_is_told_once_per_confirm_about_companies_if_any_company_rule_changed() {
        let repo = Arc::new(Repo {
            sharing_owners: vec![
                owner("macro|both@example.com", MergeRecordType::Contact),
                owner("macro|people@example.com", MergeRecordType::Contact),
                owner("macro|both@example.com", MergeRecordType::Company),
                owner("macro|people@example.com", MergeRecordType::Contact),
            ],
            ..Repo::default()
        });
        let notices = Arc::new(Notices::default());
        service(&repo, true, &Arc::new(Effects::default()))
            .with_notices(notices.clone())
            .commit(&receipt(TeamRole::Admin), &command())
            .await
            .unwrap();
        let sent = notices.0.lock().unwrap().clone();
        assert_eq!(sent.len(), 1, "one call for the confirm");
        assert_eq!(sent[0].1, outcome().merge_id, "keyed by the company merge");
        assert_eq!(
            sent[0].2,
            vec![
                owner("macro|both@example.com", MergeRecordType::Company),
                owner("macro|people@example.com", MergeRecordType::Contact),
            ]
        );
    }

    #[tokio::test]
    async fn people_are_merged_only_with_a_company_merge() {
        let repo = Arc::new(Repo::default());
        let people = MergeCommand {
            targets: MergeTargets::new(
                MergeRecordType::Contact,
                Uuid::from_u128(1),
                [Uuid::from_u128(2)],
            )
            .unwrap(),
            people: vec![PeopleMergeChoice {
                targets: MergeTargets::new(
                    MergeRecordType::Contact,
                    Uuid::from_u128(4),
                    [Uuid::from_u128(5)],
                )
                .unwrap(),
                sharing_rules: SharingRulesChoice::Keep,
            }],
            ..command()
        };
        assert!(matches!(
            service(&repo, true, &Arc::new(Effects::default()))
                .commit(&receipt(TeamRole::Admin), &people)
                .await,
            Err(MergeError::Invalid(_))
        ));
        assert!(repo.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_people_merges_review_shows_its_reader_only_what_they_can_open() {
        let [open, hidden] = [Uuid::from_u128(10), Uuid::from_u128(11)];
        let mut preview = reviewed(open, hidden);
        let mut people = reviewed(open, hidden);
        people.moves.references = 2;
        people.reference_holders = vec![
            ReferenceHolder {
                entity_type: PropertyEntityType::Task,
                entity_id: "shared-task".into(),
                owner: None,
            },
            ReferenceHolder {
                entity_type: PropertyEntityType::Task,
                entity_id: "private-task".into(),
                owner: None,
            },
        ];
        preview.people_merges = Some(PeopleMerges {
            groups: vec![PeopleMergeGroup {
                addresses: vec!["pat@kept.example.com".into()],
                people: Vec::new(),
                keep: Uuid::from_u128(20),
                review: Some(people.into()),
                blocked: None,
            }],
            too_many_groups: None,
            max_groups: 50,
        });
        let repo = Arc::new(Repo {
            preview: Some(preview),
            ..Repo::default()
        });
        let preview = service(&repo, true, &Arc::new(Effects::default()))
            .with_pipeline_access(Arc::new(Pipelines(HashSet::from([open]))))
            .with_reference_access(Arc::new(Entities(HashSet::from([
                "shared-task".to_string()
            ]))))
            .preview(&receipt(TeamRole::Admin), &command().targets, &[])
            .await
            .unwrap();
        let review = preview.people_merges.unwrap().groups[0]
            .review
            .clone()
            .unwrap();
        assert_eq!(
            review
                .shared_pipelines
                .iter()
                .map(|shared| shared.pipeline_id)
                .collect::<Vec<_>>(),
            vec![open]
        );
        assert_eq!(review.moves.pipeline_entries, 2);
        assert_eq!(review.moves.references, 1);
    }

    #[tokio::test]
    async fn a_merge_of_people_tells_teammates_people_were_merged() {
        let owners = vec![owner("macro|sharer@example.com", MergeRecordType::Contact)];
        let repo = Arc::new(Repo {
            sharing_owners: owners.clone(),
            ..Repo::default()
        });
        let notices = Arc::new(Notices::default());
        let people = MergeCommand {
            targets: MergeTargets::new(
                MergeRecordType::Contact,
                Uuid::from_u128(1),
                [Uuid::from_u128(2)],
            )
            .unwrap(),
            ..command()
        };
        service(&repo, true, &Arc::new(Effects::default()))
            .with_notices(notices.clone())
            .commit(&receipt(TeamRole::Admin), &people)
            .await
            .unwrap();
        let sent = notices.0.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].2, owners);
    }
}

fn linkedin_person(n: u128, url: Option<&str>) -> MergingContact {
    MergingContact {
        contact_id: id(n),
        name: None,
        company: None,
        company_domains: Vec::new(),
        addresses: Vec::new(),
        linkedin_url: url.map(str::to_owned),
        role: None,
    }
}

#[test]
fn the_kept_persons_linkedin_wins_and_differing_ones_are_shown() {
    let plan = plan_linkedin(
        &linkedin_person(5, Some("https://www.linkedin.com/in/kept")),
        &[
            linkedin_person(3, Some("https://www.linkedin.com/in/kept")),
            linkedin_person(2, Some("https://www.linkedin.com/in/other")),
            linkedin_person(4, None),
        ],
    );
    assert_eq!(
        plan.kept.as_deref(),
        Some("https://www.linkedin.com/in/kept")
    );
    assert_eq!(plan.moved_from, None);
    let conflict = plan.conflict.unwrap();
    assert_eq!(conflict.kept, "https://www.linkedin.com/in/kept");
    assert_eq!(
        conflict.dropped,
        vec![DroppedLinkedin {
            record_id: id(2),
            url: "https://www.linkedin.com/in/other".into(),
        }]
    );
}

#[test]
fn a_kept_person_without_linkedin_takes_the_first_merged_persons_by_id() {
    let plan = plan_linkedin(
        &linkedin_person(1, None),
        &[
            linkedin_person(9, Some("https://www.linkedin.com/in/later")),
            linkedin_person(4, Some("https://www.linkedin.com/in/first")),
        ],
    );
    assert_eq!(
        plan.kept.as_deref(),
        Some("https://www.linkedin.com/in/first")
    );
    assert_eq!(plan.moved_from, Some(id(4)));
    assert_eq!(
        plan.conflict.map(|conflict| conflict.dropped),
        Some(vec![DroppedLinkedin {
            record_id: id(9),
            url: "https://www.linkedin.com/in/later".into(),
        }])
    );
}

#[test]
fn people_without_linkedin_or_with_the_same_one_have_no_conflict() {
    assert_eq!(
        plan_linkedin(&linkedin_person(1, None), &[linkedin_person(2, None)]),
        LinkedinPlan::default()
    );
    let same = plan_linkedin(
        &linkedin_person(1, Some("https://www.linkedin.com/in/ada")),
        &[linkedin_person(2, Some("https://www.linkedin.com/in/ada"))],
    );
    assert_eq!(
        same.kept.as_deref(),
        Some("https://www.linkedin.com/in/ada")
    );
    assert_eq!(same.conflict, None);
}

fn person_with_role(n: u128, role: Option<&str>) -> MergingContact {
    MergingContact {
        contact_id: id(n),
        name: None,
        company: None,
        company_domains: Vec::new(),
        addresses: Vec::new(),
        linkedin_url: None,
        role: role.map(str::to_owned),
    }
}

#[test]
fn the_kept_persons_role_wins_and_differing_ones_are_shown() {
    let plan = plan_role(
        &person_with_role(5, Some("Owner")),
        &[
            person_with_role(3, Some("Owner")),
            person_with_role(2, Some("Head of Sales")),
            person_with_role(4, None),
        ],
    );
    assert_eq!(plan.kept.as_deref(), Some("Owner"));
    assert_eq!(
        plan.conflict,
        Some(RoleConflict {
            kept: "Owner".into(),
            dropped: vec![DroppedRole {
                record_id: id(2),
                role: "Head of Sales".into(),
            }],
        })
    );
}

#[test]
fn a_kept_person_without_a_role_takes_the_first_merged_persons_by_id() {
    let plan = plan_role(
        &person_with_role(1, None),
        &[
            person_with_role(9, Some("CTO")),
            person_with_role(4, Some("Founder")),
        ],
    );
    assert_eq!(plan.kept.as_deref(), Some("Founder"));
    assert_eq!(
        plan.conflict.map(|conflict| conflict.dropped),
        Some(vec![DroppedRole {
            record_id: id(9),
            role: "CTO".into(),
        }])
    );
    assert_eq!(
        plan_role(&person_with_role(1, None), &[person_with_role(2, None)]),
        RolePlan::default()
    );
}

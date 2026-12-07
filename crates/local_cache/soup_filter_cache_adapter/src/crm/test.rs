use crate::properties::augment_authoritative;
use cache_core::{
    engine::{Engine, NetworkWrite},
    predicate::{PredicateIndexStorage, ProjectionIncompleteKind, ProjectionMutation},
};
use predicate_index::OptimisticProjectionMutation;
use serde_json::{Map, Value, json};

/// The CRM selections of the web's `SoupItemFields`, aliases included.
const PAGE: &str = r#"query Soup { user { id soup(input: {initial: {}}) { items {
    __typename id cacheProjection isFavorited
    ... on GraphqlSoupCrmCompany {
        crmTeamId: teamId crmCompanyName: name hidden createdAt updatedAt viewedAt
    }
    ... on GraphqlSoupCrmContact {
        contactTeamId: teamId contactCompanyId: parentCompanyId contactEmail: emailAddress
        hidden firstInteraction lastInteraction createdAt updatedAt viewedAt
    }
} } } }"#;

/// A create's mutation result: `SoupUpdated` effects carrying the same fields.
const CREATE: &str = r#"mutation CreateCrmContact { createCrmContact(input: {name: "x"}) {
    recordId result { __typename ... on GraphqlMutationSuccess { effects {
        __typename ... on SoupUpdated { item {
            __typename id cacheProjection isFavorited
            ... on GraphqlSoupCrmCompany {
                crmTeamId: teamId hidden createdAt updatedAt viewedAt
            }
            ... on GraphqlSoupCrmContact {
                contactTeamId: teamId contactCompanyId: parentCompanyId
                hidden firstInteraction lastInteraction createdAt updatedAt viewedAt
            }
        } }
    } } }
} }"#;

/// `CrmVisibilityCacheWrite`: the confirmed hide of a company and its contacts.
const VISIBILITY: &str = r#"subscription CrmVisibilityCacheWrite { soupUpdates {
    __typename ... on SoupUpdated { item {
        __typename
        ... on GraphqlSoupCrmCompany { id hidden }
        ... on GraphqlSoupCrmContact { id hidden }
    } }
} }"#;

const VIEWER: &str = "macro|viewer@crm.test";
const TEAM: &str = "7ea00000-0000-0000-0000-000000000001";
const NIL: &str = "00000000-0000-0000-0000-000000000000";

fn id(n: u128) -> String {
    uuid::Uuid::from_u128(n).to_string()
}

fn company(n: u128, hidden: bool, updated: &str, viewed: Option<&str>) -> Value {
    json!({
        "__typename": "GraphqlSoupCrmCompany", "id": id(n), "cacheProjection": null,
        "isFavorited": false, "crmTeamId": TEAM, "crmCompanyName": format!("Company {n}"),
        "hidden": hidden, "createdAt": "2026-01-01T00:00:00Z", "updatedAt": updated,
        "viewedAt": viewed,
    })
}

fn contact(n: u128, company: Option<u128>, first: &str, last: &str) -> Value {
    json!({
        "__typename": "GraphqlSoupCrmContact", "id": id(n), "cacheProjection": null,
        "isFavorited": false, "contactTeamId": TEAM,
        "contactCompanyId": company.map(id), "contactEmail": format!("c{n}@example.com"),
        "hidden": false, "firstInteraction": first, "lastInteraction": last,
        "createdAt": "2026-01-01T00:00:00Z", "updatedAt": "2026-01-01T00:00:00Z",
        "viewedAt": null,
    })
}

fn page(items: Vec<Value>) -> Value {
    json!({ "user": { "id": VIEWER, "soup": { "items": items } } })
}

fn created(items: Vec<Value>) -> Value {
    json!({ "createCrmContact": { "recordId": id(999), "result": {
        "__typename": "GraphqlMutationSuccess",
        "effects": items.into_iter().map(|item| json!({ "__typename": "SoupUpdated", "item": item })).collect::<Vec<_>>(),
    } } })
}

async fn write<S: PredicateIndexStorage>(engine: &mut Engine<S>, query: &str, data: &Value) {
    let core = crate::authoritative_projection_mutations(
        cache_core::meta::bundled_schema_ref(),
        query,
        None,
        data,
    )
    .unwrap();
    let projections = augment_authoritative(
        cache_core::meta::bundled_schema_ref(),
        engine.storage(),
        query,
        None,
        &Map::new(),
        data,
        true,
        core,
    )
    .await
    .unwrap();
    engine
        .write_query_with_registration_and_projections(
            None,
            None,
            NetworkWrite {
                query,
                operation_name: None,
                variables: &Map::new(),
                data,
                identity: Some(VIEWER),
                channel: None,
            },
            projections,
        )
        .await
        .unwrap();
}

/// Every non-CRM target pinned to a nil ID, as `defineQueryFilters` sends it.
fn filters(crm: Value) -> Value {
    let mut filters = json!({
        "documentFilter": { "literal": { "id": NIL } },
        "projectFilter": { "literal": { "projectIdSelf": NIL } },
        "chatFilter": { "literal": { "chatId": NIL } },
        "emailFilter": { "tree": { "literal": { "threadId": NIL } } },
        "channelFilter": { "literal": { "channelId": NIL } },
        "channelThreadFilter": { "literal": { "threadId": NIL } },
        "calendarEventFilter": { "literal": { "id": NIL } },
        "callFilter": { "literal": { "callId": NIL } },
        "foreignEntityFilter": { "literal": { "id": NIL } },
    });
    for (key, value) in crm.as_object().unwrap() {
        filters[key] = value.clone();
    }
    filters
}

fn quick_access() -> Value {
    filters(json!({}))
}

fn people() -> Value {
    filters(json!({
        "crmCompanyFilter": { "literal": { "id": NIL } },
        "crmContactFilter": { "literal": { "hidden": false } },
    }))
}

async fn local<S: PredicateIndexStorage>(
    engine: &mut Engine<S>,
    filters: Value,
    sort: &str,
    direction: &str,
) -> Vec<String> {
    let crate::SoupFilterCompileOutcome::Supported(query) =
        crate::compile_current_filter_request(filters, sort, direction, 500).unwrap()
    else {
        panic!("the CRM list compiles to the local index")
    };
    engine
        .reconcile_predicate_index(&query, &[])
        .await
        .unwrap()
        .value
        .keys
        .into_iter()
        .map(|key| key.as_str().to_owned())
        .collect()
}

fn companies(ids: &[u128]) -> Vec<String> {
    ids.iter()
        .map(|n| format!("GraphqlSoupCrmCompany:{}", id(*n)))
        .collect()
}

fn contacts(ids: &[u128]) -> Vec<String> {
    ids.iter()
        .map(|n| format!("GraphqlSoupCrmContact:{}", id(*n)))
        .collect()
}

fn engine() -> Engine<cache_turso::TursoStorage> {
    Engine::new(cache_turso::TursoStorage::open_in_memory("crm").unwrap())
}

#[test]
fn quick_access_lists_visible_companies_by_view_else_update() {
    pollster::block_on(async {
        let mut engine = engine();
        write(
            &mut engine,
            PAGE,
            &page(vec![
                company(1, false, "2026-02-01T00:00:00Z", None),
                // Viewed after company 1 was updated, though updated before it.
                company(
                    2,
                    false,
                    "2026-01-15T00:00:00Z",
                    Some("2026-02-02T00:00:00Z"),
                ),
                company(3, true, "2026-03-01T00:00:00Z", None),
                company(4, false, "2026-01-10T00:00:00Z", None),
            ]),
        )
        .await;
        assert_eq!(
            local(&mut engine, quick_access(), "VIEWED_UPDATED", "DESC").await,
            companies(&[2, 1, 4])
        );
        assert_eq!(
            local(&mut engine, quick_access(), "UPDATED_AT", "DESC").await,
            companies(&[1, 2, 4])
        );
    });
}

#[test]
fn creates_enter_mounted_company_and_people_lists() {
    pollster::block_on(async {
        let mut engine = engine();
        write(
            &mut engine,
            PAGE,
            &page(vec![
                company(1, false, "2026-02-01T00:00:00Z", None),
                contact(10, Some(1), "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z"),
            ]),
        )
        .await;

        // A company create.
        write(
            &mut engine,
            CREATE,
            &created(vec![company(2, false, "2026-03-01T00:00:00Z", None)]),
        )
        .await;
        assert_eq!(
            local(&mut engine, quick_access(), "VIEWED_UPDATED", "DESC").await,
            companies(&[2, 1])
        );

        // A contact created under a company.
        write(
            &mut engine,
            CREATE,
            &created(vec![contact(
                11,
                Some(2),
                "2026-03-02T00:00:00Z",
                "2026-03-02T00:00:00Z",
            )]),
        )
        .await;
        // A team contact filed by domain returns its company's update too.
        write(
            &mut engine,
            CREATE,
            &created(vec![
                contact(12, Some(1), "2026-03-03T00:00:00Z", "2026-03-03T00:00:00Z"),
                company(1, false, "2026-03-03T00:00:00Z", None),
            ]),
        )
        .await;
        assert_eq!(
            local(&mut engine, people(), "UPDATED_AT", "DESC").await,
            contacts(&[12, 11, 10])
        );
        assert_eq!(
            local(&mut engine, quick_access(), "VIEWED_UPDATED", "DESC").await,
            companies(&[1, 2])
        );
        let filed_under_two = filters(json!({
            "crmCompanyFilter": { "literal": { "id": NIL } },
            "crmContactFilter": { "and": [
                { "literal": { "hidden": false } },
                { "literal": { "companyId": id(2) } },
            ] },
        }));
        assert_eq!(
            local(&mut engine, filed_under_two, "UPDATED_AT", "DESC").await,
            contacts(&[11])
        );
    });
}

#[test]
fn a_confirmed_hide_leaves_the_visible_lists() {
    pollster::block_on(async {
        let mut engine = engine();
        write(
            &mut engine,
            PAGE,
            &page(vec![
                company(1, false, "2026-02-01T00:00:00Z", None),
                company(2, false, "2026-01-01T00:00:00Z", None),
                contact(10, Some(1), "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z"),
                contact(11, Some(2), "2026-01-02T00:00:00Z", "2026-02-01T00:00:00Z"),
            ]),
        )
        .await;
        write(
            &mut engine,
            VISIBILITY,
            &json!({ "soupUpdates": [
                { "__typename": "SoupUpdated", "item": { "__typename": "GraphqlSoupCrmContact", "id": id(10), "hidden": true } },
                { "__typename": "SoupUpdated", "item": { "__typename": "GraphqlSoupCrmCompany", "id": id(1), "hidden": true } },
            ] }),
        )
        .await;
        assert_eq!(
            local(&mut engine, quick_access(), "VIEWED_UPDATED", "DESC").await,
            companies(&[2])
        );
        assert_eq!(
            local(&mut engine, people(), "UPDATED_AT", "DESC").await,
            contacts(&[11])
        );
    });
}

#[test]
fn a_create_enters_a_full_quick_access_window() {
    pollster::block_on(async {
        let mut engine = engine();
        // A full server page: 500 visible companies, the latest first.
        let updated = |n: u128| {
            format!(
                "2026-01-01T{:02}:{:02}:{:02}Z",
                n / 3600,
                n / 60 % 60,
                n % 60
            )
        };
        let seeded: Vec<u128> = (1..=500).rev().collect();
        write(
            &mut engine,
            PAGE,
            &page(
                seeded
                    .iter()
                    .map(|n| company(*n, false, &updated(*n), None))
                    .collect(),
            ),
        )
        .await;
        let baseline: Vec<_> = seeded
            .iter()
            .map(|n| {
                crate::reconciliation_baseline_entry(
                    format!("GraphqlSoupCrmCompany:{}", id(*n)),
                    &updated(*n),
                )
                .unwrap()
            })
            .collect();
        write(
            &mut engine,
            CREATE,
            &created(vec![company(1000, false, "2026-02-01T00:00:00Z", None)]),
        )
        .await;

        let crate::SoupFilterCompileOutcome::Supported(query) =
            crate::compile_current_filter_request(quick_access(), "VIEWED_UPDATED", "DESC", 500)
                .unwrap()
        else {
            panic!("the CRM list compiles to the local index")
        };
        let keys: Vec<String> = engine
            .reconcile_predicate_index(&query, &baseline)
            .await
            .unwrap()
            .value
            .keys
            .into_iter()
            .map(|key| key.as_str().to_owned())
            .collect();
        // The new company leads; the window stays bounded. Reconciliation keeps
        // the server's last row too, so the window holds the limit plus one
        // until the next server page replaces the baseline.
        let mut expected = companies(&[1000]);
        expected.extend(companies(&seeded));
        assert_eq!(keys, expected);
    });
}

fn mutations(query: &str, data: &Value) -> Vec<ProjectionMutation> {
    crate::authoritative_projection_mutations(
        cache_core::meta::bundled_schema_ref(),
        query,
        None,
        data,
    )
    .unwrap()
}

#[test]
fn patches_that_cannot_decide_viewed_updated_leave_the_record_dirty() {
    let query = r#"query Soup { user { id soup(input: {initial: {}}) { items {
        __typename ... on GraphqlSoupCrmCompany { id updatedAt }
    } } } }"#;
    let data = page(vec![json!({
        "__typename": "GraphqlSoupCrmCompany", "id": id(1), "updatedAt": "2026-02-01T00:00:00Z",
    })]);
    assert!(matches!(
        mutations(query, &data).as_slice(),
        [ProjectionMutation::MarkIncomplete {
            kind: ProjectionIncompleteKind::Dirty,
            ..
        }]
    ));

    // Viewed or explicitly unviewed with its update key decides it.
    let query = r#"query Soup { user { id soup(input: {initial: {}}) { items {
        __typename ... on GraphqlSoupCrmCompany { id updatedAt viewedAt }
    } } } }"#;
    let data = page(vec![json!({
        "__typename": "GraphqlSoupCrmCompany", "id": id(1),
        "updatedAt": "2026-02-01T00:00:00Z", "viewedAt": null,
    })]);
    let result = mutations(query, &data);
    let [ProjectionMutation::Patch { sorts, .. }] = result.as_slice() else {
        panic!("a patch")
    };
    assert_eq!(sorts.len(), 2);
}

#[test]
fn contact_patches_read_interactions_not_lifecycle_times() {
    // `CrmContactCacheWrite` sends the lifecycle `updatedAt`, which is no sort key.
    let query = r#"subscription CrmContactCacheWrite { soupUpdates {
        __typename ... on SoupUpdated { item {
            __typename ... on GraphqlSoupCrmContact { id parentCompanyId updatedAt }
        } }
    } }"#;
    let data = json!({ "soupUpdates": [{ "__typename": "SoupUpdated", "item": {
        "__typename": "GraphqlSoupCrmContact", "id": id(10), "parentCompanyId": null,
        "updatedAt": "2026-02-01T00:00:00Z",
    } }] });
    let result = mutations(query, &data);
    let [ProjectionMutation::Patch { exact, sorts, .. }] = result.as_slice() else {
        panic!("a patch")
    };
    assert!(sorts.is_empty());
    assert_eq!(exact.len(), 1);
    assert!(
        exact[0].values.is_empty(),
        "an unfiled contact has no company fact"
    );
}

#[test]
fn optimism_only_patches_crm_records() {
    let mutations = crate::optimistic_projection_mutations(
        &created(vec![company(2, false, "2026-03-01T00:00:00Z", None)]),
        0,
    );
    assert!(matches!(
        mutations.as_slice(),
        [OptimisticProjectionMutation::Patch { .. }]
    ));
}

#[test]
fn a_field_no_input_names_never_changes_a_crm_document() {
    // What keeps CRM documents complete through a schema change that removes
    // a field they do not read.
    let schema = cache_core::meta::bundled_schema_ref();
    let resolved = |typename: &'static str, inputs: &[&str]| {
        let mut object = Map::new();
        for field in inputs {
            object.insert(
                (*field).to_owned(),
                match *field {
                    "id" => json!(id(1)),
                    "teamId" => json!(TEAM),
                    "parentCompanyId" => json!(id(2)),
                    "hidden" => json!(false),
                    "viewedAt" => Value::Null,
                    _ => json!("2026-01-01T00:00:00Z"),
                },
            );
        }
        (typename, object)
    };
    let mut checked = 0;
    for (typename, object) in [
        resolved(super::COMPANY, super::COMPANY_INPUTS),
        resolved(super::CONTACT, super::CONTACT_INPUTS),
    ] {
        let key = predicate_index::RecordKey::new(format!("{typename}:{}", id(1))).unwrap();
        let partition = crate::projection_partition(typename).unwrap();
        let project = |object: &Map<String, Value>| {
            super::authoritative(key.clone(), partition.clone(), object)
        };
        let document = project(&object).unwrap();
        assert!(matches!(document, ProjectionMutation::Replace(_)));
        let inputs = crate::projection_inputs();
        let read = inputs
            .fields()
            .filter(|(owner, _)| *owner == typename)
            .map(|(_, field)| field)
            .collect::<std::collections::BTreeSet<_>>();
        for field in &schema.type_meta(typename).unwrap().fields {
            if read.contains(field.name.as_str()) {
                continue;
            }
            for value in [
                Value::Null,
                json!("2026-02-01T00:00:00Z"),
                json!(1),
                json!(true),
                json!([]),
            ] {
                let mut changed = object.clone();
                changed.insert(field.name.clone(), value);
                assert_eq!(
                    project(&changed),
                    Ok(document.clone()),
                    "{typename}.{}",
                    field.name
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 100, "{checked}");
}

/// A first page; `Soup` and `SoupPreviewPage` both make it evidence.
const FIRST_PAGE: &str = r#"query OPERATION($input: SoupInput!) { user { id soup(input: $input) {
    items {
        __typename id cacheProjection isFavorited
        ... on GraphqlSoupCrmCompany {
            crmTeamId: teamId crmCompanyName: name hidden createdAt updatedAt viewedAt
        }
        ... on GraphqlSoupCrmContact {
            contactTeamId: teamId contactCompanyId: parentCompanyId contactEmail: emailAddress
            hidden firstInteraction lastInteraction createdAt updatedAt viewedAt
        }
    }
    nextCursor
} } }"#;

async fn write_first_page<S: PredicateIndexStorage>(
    engine: &mut Engine<S>,
    operation: &str,
    filters: Value,
    sort: &str,
    items: Vec<Value>,
    next: Value,
) {
    let variables = json!({ "input": { "initial": {
        "filters": filters, "sortMethod": sort, "sortDirection": "DESC", "limit": 100,
    } } })
    .as_object()
    .unwrap()
    .clone();
    let data = json!({ "user": { "id": VIEWER, "soup": { "items": items, "nextCursor": next } } });
    let schema = cache_core::meta::bundled_schema_ref();
    let query = FIRST_PAGE.replace("OPERATION", operation);
    let core =
        crate::authoritative_projection_mutations(schema, &query, Some(operation), &data).unwrap();
    let projections = augment_authoritative(
        schema,
        engine.storage(),
        &query,
        Some(operation),
        &variables,
        &data,
        true,
        core,
    )
    .await
    .unwrap();
    engine
        .write_query_with_registration_and_projections(
            None,
            None,
            NetworkWrite {
                query: &query,
                operation_name: Some(operation),
                variables: &variables,
                data: &data,
                identity: Some(VIEWER),
                channel: None,
            },
            projections,
        )
        .await
        .unwrap();
}

#[test]
fn a_first_page_drops_cached_records_the_server_left_out_of_its_range() {
    pollster::block_on(async {
        let mut engine = engine();
        let at = |day: u32| format!("2026-03-{day:02}T00:00:00Z");
        // Contact 13 is newest, 10 oldest; 12 later became hidden elsewhere,
        // or lost its email to another contact.
        write(
            &mut engine,
            PAGE,
            &page(
                (10..=13)
                    .map(|n| contact(n, None, &at(1), &at(n as u32 - 9)))
                    .collect(),
            ),
        )
        .await;
        assert_eq!(
            local(&mut engine, people(), "UPDATED_AT", "DESC").await,
            contacts(&[13, 12, 11, 10])
        );

        // A page that ends at 11 says nothing about 10, after it.
        write_first_page(
            &mut engine,
            "Soup",
            people(),
            "UPDATED_AT",
            vec![
                contact(13, None, &at(1), &at(4)),
                contact(11, None, &at(1), &at(2)),
            ],
            json!("next"),
        )
        .await;
        assert_eq!(
            local(&mut engine, people(), "UPDATED_AT", "DESC").await,
            contacts(&[13, 11, 10])
        );

        // Listed again, the contact is back.
        write(
            &mut engine,
            PAGE,
            &page(vec![contact(12, None, &at(1), &at(3))]),
        )
        .await;
        assert_eq!(
            local(&mut engine, people(), "UPDATED_AT", "DESC").await,
            contacts(&[13, 12, 11, 10])
        );
    });
}

#[test]
fn an_exhausted_first_page_drops_every_omitted_company() {
    pollster::block_on(async {
        let mut engine = engine();
        write(
            &mut engine,
            PAGE,
            &page(vec![
                company(1, false, "2026-02-01T00:00:00Z", None),
                company(2, false, "2026-01-01T00:00:00Z", None),
            ]),
        )
        .await;
        write_first_page(
            &mut engine,
            "SoupPreviewPage",
            quick_access(),
            "VIEWED_UPDATED",
            vec![company(1, false, "2026-02-01T00:00:00Z", None)],
            Value::Null,
        )
        .await;
        assert_eq!(
            local(&mut engine, quick_access(), "VIEWED_UPDATED", "DESC").await,
            companies(&[1])
        );
    });
}

#[test]
fn a_page_that_is_not_a_crm_list_is_no_evidence() {
    pollster::block_on(async {
        let mut engine = engine();
        write(
            &mut engine,
            PAGE,
            &page(vec![
                company(1, false, "2026-02-01T00:00:00Z", None),
                company(2, false, "2026-01-01T00:00:00Z", None),
            ]),
        )
        .await;
        // A general Soup list also lists documents, so it is not CRM-only.
        write_first_page(
            &mut engine,
            "Soup",
            json!({}),
            "UPDATED_AT",
            vec![company(1, false, "2026-02-01T00:00:00Z", None)],
            Value::Null,
        )
        .await;
        assert_eq!(
            local(&mut engine, quick_access(), "VIEWED_UPDATED", "DESC").await,
            companies(&[1, 2])
        );
    });
}

#[test]
fn a_first_page_keeps_contacts_hidden_behind_a_listed_email() {
    pollster::block_on(async {
        let mut engine = engine();
        let with_email = |n: u128, last: &str, email: &str| {
            let mut record = contact(n, None, "2026-01-01T00:00:00Z", last);
            record["contactEmail"] = json!(email);
            record
        };
        write(
            &mut engine,
            PAGE,
            &page(vec![
                with_email(20, "2026-03-02T00:00:00Z", "same@example.com"),
                with_email(21, "2026-03-01T00:00:00Z", " Same@Example.com"),
            ]),
        )
        .await;
        write_first_page(
            &mut engine,
            "Soup",
            people(),
            "UPDATED_AT",
            vec![with_email(20, "2026-03-02T00:00:00Z", "same@example.com")],
            Value::Null,
        )
        .await;
        // Contact 21 stays indexed: it enters once contact 20 leaves.
        assert_eq!(
            local(&mut engine, people(), "UPDATED_AT", "DESC").await,
            contacts(&[20, 21])
        );
    });
}

#[test]
fn a_first_page_drops_a_same_email_contact_that_would_outrank_the_listed_one() {
    pollster::block_on(async {
        let mut engine = engine();
        let with_email = |n: u128, last: &str| {
            let mut record = contact(n, None, "2026-01-01T00:00:00Z", last);
            record["contactEmail"] = json!("same@example.com");
            record
        };
        write(
            &mut engine,
            PAGE,
            &page(vec![
                with_email(20, "2026-03-02T00:00:00Z"),
                with_email(21, "2026-03-01T00:00:00Z"),
            ]),
        )
        .await;
        // Contact 20 was hidden elsewhere, so the server keeps 21 instead.
        write_first_page(
            &mut engine,
            "Soup",
            people(),
            "UPDATED_AT",
            vec![with_email(21, "2026-03-01T00:00:00Z")],
            Value::Null,
        )
        .await;
        assert_eq!(
            local(&mut engine, people(), "UPDATED_AT", "DESC").await,
            contacts(&[21])
        );
    });
}

#[test]
fn an_exhausted_first_page_drops_more_omitted_records_than_one_index_page() {
    pollster::block_on(async {
        let mut engine = engine();
        let stale: Vec<_> = (1..=600)
            .map(|n| company(n, false, "2026-01-01T00:00:00Z", None))
            .collect();
        write(&mut engine, PAGE, &page(stale)).await;
        write_first_page(
            &mut engine,
            "SoupPreviewPage",
            quick_access(),
            "VIEWED_UPDATED",
            vec![],
            Value::Null,
        )
        .await;
        assert_eq!(
            local(&mut engine, quick_access(), "VIEWED_UPDATED", "DESC").await,
            companies(&[])
        );
    });
}

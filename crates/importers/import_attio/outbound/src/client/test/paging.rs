//! Records and attribute paging, including a workspace that changes
//! mid-read.

use super::*;

/// A records page of `count` copies of the first documented company, each
/// with its own id.
fn company_page(first: u128, count: u32) -> ApiResponse {
    let template: serde_json::Value = serde_json::from_str(RECORDS_COMPANIES).unwrap();
    let company = template["data"][0].clone();
    let data: Vec<serde_json::Value> = (0..u128::from(count))
        .map(|n| {
            let mut company = company.clone();
            company["id"]["record_id"] = Uuid::from_u128(first + n).to_string().into();
            company
        })
        .collect();
    answer(
        StatusCode::OK,
        &serde_json::json!({ "data": data }).to_string(),
    )
}

/// The documented workspace without deals up to the companies records
/// query, then `companies` answers in turn and the documented people.
fn companies_in_turn(companies: Vec<ApiResponse>) -> Vec<ApiResponse> {
    let mut responses = vec![
        ok(SELF),
        ok(OBJECTS_WITHOUT_DEALS),
        ok(WORKSPACE_MEMBERS),
        ok(ATTRIBUTES_COMPANIES),
        ok(ATTRIBUTES_PEOPLE),
    ];
    responses.extend(companies);
    responses.push(ok(RECORDS_PEOPLE));
    responses
}

/// When every documented company was created.
const DOCUMENTED_MOMENT: &str = "2022-11-21T13:22:49.061281000Z";

#[tokio::test(start_paused = true)]
async fn a_full_page_reads_its_last_moment_whole_then_moves_past_it() {
    // Every documented company was created at one moment: a full first page
    // is followed by one exact-moment query, then the next page after it.
    let (fake, service) = connected(companies_in_turn(vec![
        company_page(1, 500),
        company_page(1, 503),
        answer(StatusCode::OK, r#"{"data": []}"#),
    ]));
    let inventory = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap();

    assert_eq!(inventory.companies.len(), 503);
    let queries: Vec<_> = fake
        .api_calls()
        .iter()
        .filter(|call| call.url.ends_with("/companies/records/query"))
        .map(|call| {
            let body = call.body.clone().unwrap();
            (body["limit"].clone(), body["filter"].clone())
        })
        .collect();
    assert_eq!(
        queries,
        [
            (serde_json::json!(500), serde_json::Value::Null),
            (
                serde_json::json!(2000),
                serde_json::json!({ "created_at": { "$eq": DOCUMENTED_MOMENT } })
            ),
            (
                serde_json::json!(500),
                serde_json::json!({ "created_at": { "$gt": DOCUMENTED_MOMENT } })
            ),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_moment_holding_more_records_than_one_query_reads_fails_the_read() {
    let (_, service) = connected(companies_in_turn(vec![
        company_page(1, 500),
        company_page(1, 2000),
    ]));
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(
            error,
            AttioError::TooManyAtOneMoment {
                object: Object::Companies
            }
        ),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_page_that_ignores_the_created_at_filter_fails_the_read() {
    // After the documented moment, the provider answers records of it again.
    let (_, service) = connected(companies_in_turn(vec![
        company_page(1, 500),
        company_page(1, 500),
        company_page(1, 500),
    ]));
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::Decode(_)), "{error:?}");
}

#[test]
fn next_offset_follows_attios_pagination_guide() {
    assert_eq!(next_offset(0, 500, 500, "records").unwrap(), Some(500));
    assert_eq!(next_offset(500, 499, 500, "records").unwrap(), None);
    assert_eq!(next_offset(0, 0, 500, "records").unwrap(), None);
    assert!(next_offset(0, 501, 500, "records").is_err());
}

/// An inventory read against the stand-in, with `between` run after each
/// companies records query is answered, as an edit made in Attio mid-read.
async fn read_changing(
    standin: AttioStandin,
    between: impl Fn(&AttioStandin, usize) + Send + Sync + 'static,
) -> Inventory {
    let answered = Arc::new(Mutex::new(0_usize));
    let model = standin.clone();
    let fake = FakeConnectors::new()
        .with_catalog_app(ATTIO_APP)
        .with_connection(
            &user(),
            FakeConnection::app(ATTIO_APP)
                .naming_its_account()
                .answering_with(move |call| {
                    let response = model.respond(&call.method, &call.url, call.body.as_ref());
                    if call.url.ends_with("/v2/objects/companies/records/query") {
                        let mut answered = answered.lock().unwrap();
                        *answered += 1;
                        between(&model, *answered);
                    }
                    response
                }),
        );
    connections(Arc::new(fake.build()))
        .inventory(&user(), &|_| {})
        .await
        .unwrap()
}

fn company_ids(inventory: &Inventory) -> Vec<RecordId> {
    inventory
        .companies
        .iter()
        .map(|company| company.id)
        .collect()
}

#[tokio::test]
async fn a_record_deleted_before_the_page_boundary_does_not_hide_the_next_one() {
    let standin = AttioStandin::new().with_generated_companies(501, 1);

    let inventory = read_changing(standin, |standin, answered| {
        if answered == 1 {
            standin.delete(Object::Companies, AttioStandin::generated_company(0));
        }
    })
    .await;

    let ids = company_ids(&inventory);
    assert!(ids.contains(&AttioStandin::generated_company(500)));
    assert_eq!(ids.len(), 501, "the first page's 500 and the 501st");
}

#[tokio::test]
async fn an_insert_and_a_delete_mid_read_lose_no_surviving_record() {
    let standin = AttioStandin::new().with_generated_companies(1000, 1);

    let inventory = read_changing(standin, |standin, answered| {
        if answered == 1 {
            standin.delete(Object::Companies, AttioStandin::generated_company(10));
            standin.insert_generated_company(2000, 5000);
        }
    })
    .await;

    let ids: HashSet<RecordId> = company_ids(&inventory).into_iter().collect();
    let survivors = (0..1000)
        .filter(|n| *n != 10)
        .map(AttioStandin::generated_company);
    for survivor in survivors {
        assert!(ids.contains(&survivor), "{survivor} was skipped");
    }
    assert!(ids.contains(&AttioStandin::generated_company(2000)));
}

#[tokio::test]
async fn records_created_at_one_moment_beyond_a_page_are_all_read() {
    let standin = AttioStandin::new().with_generated_companies(1200, 0);

    let inventory = read_changing(standin, |_, _| {}).await;

    let ids: HashSet<RecordId> = company_ids(&inventory).into_iter().collect();
    assert_eq!(ids.len(), 1200);
    assert_eq!(inventory.companies.len(), 1200);
}

/// A full attributes page of `count` copies of the first documented company
/// attribute, each with its own id and slug.
fn attribute_page(count: u32) -> ApiResponse {
    let template: serde_json::Value = serde_json::from_str(ATTRIBUTES_COMPANIES).unwrap();
    let attribute = template["data"][0].clone();
    let data: Vec<serde_json::Value> = (0..u128::from(count))
        .map(|n| {
            let mut attribute = attribute.clone();
            attribute["id"]["attribute_id"] = Uuid::from_u128(0xa77 + n).to_string().into();
            attribute["api_slug"] = format!("custom_{n}").into();
            attribute["is_system_attribute"] = false.into();
            attribute
        })
        .collect();
    answer(
        StatusCode::OK,
        &serde_json::json!({ "data": data }).to_string(),
    )
}

#[tokio::test(start_paused = true)]
async fn an_attributes_page_repeated_by_an_ignored_offset_fails_the_read() {
    let (_, service) = connected(vec![
        ok(SELF),
        ok(OBJECTS_WITHOUT_DEALS),
        ok(WORKSPACE_MEMBERS),
        attribute_page(100),
        attribute_page(100),
        attribute_page(0),
        ok(ATTRIBUTES_PEOPLE),
        ok(RECORDS_COMPANIES),
        ok(RECORDS_PEOPLE),
    ]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::Decode(_)), "{error:?}");
}

#[tokio::test]
async fn a_delete_right_after_the_same_moment_probe_skips_no_survivor() {
    // 501 companies created at one moment; record 0 is deleted right after
    // the second companies query is answered.
    let standin = AttioStandin::new().with_generated_companies(501, 0);

    let inventory = read_changing(standin, |standin, answered| {
        if answered == 2 {
            standin.delete(Object::Companies, AttioStandin::generated_company(0));
        }
    })
    .await;

    let ids: HashSet<RecordId> = company_ids(&inventory).into_iter().collect();
    for survivor in (1..501).map(AttioStandin::generated_company) {
        assert!(ids.contains(&survivor), "{survivor} was skipped");
    }
}

#[tokio::test]
async fn a_delete_when_the_moment_ends_inside_a_page_skips_no_survivor() {
    // 501 companies at one moment, then 10 later ones.
    let standin = AttioStandin::new().with_generated_companies(501, 0);
    for n in 0..10 {
        standin.insert_generated_company(1000 + n, 60 + i64::from(n));
    }

    let inventory = read_changing(standin, |standin, answered| {
        if answered == 2 {
            standin.delete(Object::Companies, AttioStandin::generated_company(0));
        }
    })
    .await;

    let ids: HashSet<RecordId> = company_ids(&inventory).into_iter().collect();
    let survivors = (1..501)
        .chain(1000..1010)
        .map(AttioStandin::generated_company);
    for survivor in survivors {
        assert!(ids.contains(&survivor), "{survivor} was skipped");
    }
}

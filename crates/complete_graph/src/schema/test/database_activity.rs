use super::*;

pub(super) const VIEWABLE_DATABASE_ID: &str = "0199a000-0000-7000-8000-00000000d0d0";

#[tokio::test]
async fn database_activity_reads_the_timeline_of_a_database_the_viewer_can_see() {
    let harness = harness();
    let hidden_database_id = "0199a000-0000-7000-8000-00000000d1d1";
    harness.activity_reader.set_records(vec![
        activity_record(
            2,
            ModelEntityType::Database,
            VIEWABLE_DATABASE_ID,
            activity::RecordedAction::Known(activity::Action::Edited),
            200,
        ),
        activity_record(
            1,
            ModelEntityType::Database,
            VIEWABLE_DATABASE_ID,
            activity::RecordedAction::Known(activity::Action::Created),
            100,
        ),
        activity_record(
            3,
            ModelEntityType::Database,
            hidden_database_id,
            activity::RecordedAction::Known(activity::Action::Edited),
            300,
        ),
    ]);

    let visible = harness
        .execute(&format!(
            r#"{{ user {{ databaseActivity(databaseId: "{VIEWABLE_DATABASE_ID}", limit: 5) {{ id entityType entityId actorId action {{ __typename }} }} }} }}"#
        ))
        .await;
    assert!(visible.errors.is_empty(), "{:?}", visible.errors);
    assert_eq!(
        visible.data,
        async_graphql::value!({
            "user": {
                "databaseActivity": [
                    {
                        "id": Uuid::from_u128(2).to_string(),
                        "entityType": "DATABASE",
                        "entityId": VIEWABLE_DATABASE_ID,
                        "actorId": VALID_USER_ID,
                        "action": { "__typename": "GraphqlActivityEdited" },
                    },
                    {
                        "id": Uuid::from_u128(1).to_string(),
                        "entityType": "DATABASE",
                        "entityId": VIEWABLE_DATABASE_ID,
                        "actorId": VALID_USER_ID,
                        "action": { "__typename": "GraphqlActivityCreated" },
                    },
                ],
            },
        })
    );

    let hidden = harness
        .execute(&format!(
            r#"{{ user {{ databaseActivity(databaseId: "{hidden_database_id}") {{ id }} }} }}"#
        ))
        .await;
    assert_eq!(
        hidden
            .errors
            .iter()
            .map(|error| error.message.as_str())
            .collect::<Vec<_>>(),
        ["database not found"]
    );
    assert_eq!(
        harness
            .activity_reader
            .edge_calls
            .lock()
            .expect("activity edge calls lock")
            .iter()
            .flatten()
            .map(|key| (key.entity.entity_id.to_string(), key.limit))
            .collect::<Vec<_>>(),
        [(VIEWABLE_DATABASE_ID.to_owned(), 5)],
        "a database the viewer cannot see is never read"
    );
}

struct DenyActivityPayloads;
impl activity::ActivityPayloadVisibility for DenyActivityPayloads {
    fn filter_payloads(
        &self,
        viewer: Option<MacroUserIdStr<'static>>,
        _: Vec<activity::ActivityRecord>,
    ) -> std::pin::Pin<
        Box<
            dyn Future<
                    Output = Result<
                        Vec<activity::ActivityRecord>,
                        Box<dyn std::error::Error + Send + Sync>,
                    >,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            assert_eq!(viewer.unwrap().as_ref(), VALID_USER_ID);
            Ok(Vec::new())
        })
    }
}

#[tokio::test]
async fn database_activity_filters_payloads_for_the_authenticated_viewer() {
    let harness = harness();
    harness.activity_reader.set_records(vec![activity_record(
        1,
        ModelEntityType::Database,
        VIEWABLE_DATABASE_ID,
        activity::RecordedAction::Known(activity::Action::Edited),
        100,
    )]);
    let response = harness.schema.execute(
        harness.request(
            &format!("{{ user {{ databaseActivity(databaseId: \"{VIEWABLE_DATABASE_ID}\") {{ id }} }} }}"),
            authenticated_parts(),
        ).data(MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap())
        .data(graphql_activity::entity_activity_loader(
            harness.activity_reader.clone(),
            Some(MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap()),
            Arc::new(DenyActivityPayloads),
        )),
    ).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        async_graphql::value!({ "user": { "databaseActivity": [] } })
    );
}

#[derive(Default)]
struct CountingActivityPayloads {
    calls: std::sync::atomic::AtomicUsize,
    records: std::sync::atomic::AtomicUsize,
}

impl activity::ActivityPayloadVisibility for CountingActivityPayloads {
    fn filter_payloads(
        &self,
        viewer: Option<MacroUserIdStr<'static>>,
        records: Vec<activity::ActivityRecord>,
    ) -> activity::ActivityPayloadFuture<'_> {
        Box::pin(async move {
            assert_eq!(viewer.unwrap().as_ref(), VALID_USER_ID);
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.records
                .fetch_add(records.len(), std::sync::atomic::Ordering::SeqCst);
            Ok(records)
        })
    }
}

#[tokio::test]
async fn activity_edge_authorizes_one_batch_without_rechecking_aliased_rows() {
    let harness = harness();
    harness.activity_reader.set_records(
        (1..=100)
            .map(|id| {
                activity_record(
                    id,
                    ModelEntityType::Database,
                    VIEWABLE_DATABASE_ID,
                    activity::RecordedAction::Known(activity::Action::Edited),
                    id as i64,
                )
            })
            .collect(),
    );
    let policy = Arc::new(CountingActivityPayloads::default());
    let response = harness.schema.execute(
        harness.request(
            &format!("{{ user {{ a: databaseActivity(databaseId: \"{VIEWABLE_DATABASE_ID}\", limit: 99) {{ id }} b: databaseActivity(databaseId: \"{VIEWABLE_DATABASE_ID}\", limit: 100) {{ id }} }} }}"),
            authenticated_parts(),
        )
        .data(MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap())
        .data(graphql_activity::entity_activity_loader(
            harness.activity_reader.clone(),
            Some(MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap()),
            policy.clone(),
        )),
    ).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(policy.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        policy.records.load(std::sync::atomic::Ordering::SeqCst),
        100
    );
}

#[tokio::test]
async fn a_full_activity_edge_batch_authorizes_all_rows_in_one_pass() {
    let harness = harness();
    let mut keys = Vec::new();
    let mut records = Vec::new();
    for entity in 1..=500_u128 {
        let id = Uuid::from_u128(entity).to_string();
        keys.push(graphql_activity::ActivityEdgeKey {
            entity: ModelEntityType::Database.with_entity_string(id.clone()),
            limit: 100,
        });
        for row in 1..=100_u128 {
            records.push(activity_record(
                entity * 1000 + row,
                ModelEntityType::Database,
                &id,
                activity::RecordedAction::Known(activity::Action::Edited),
                100,
            ));
        }
    }
    harness.activity_reader.set_records(records);
    let policy = Arc::new(CountingActivityPayloads::default());
    let loader = graphql_activity::EntityActivityLoader::new(
        harness.activity_reader.clone(),
        Some(MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap()),
        policy.clone(),
    );
    let started = std::time::Instant::now();
    let loaded = async_graphql::dataloader::Loader::load(&loader, &keys)
        .await
        .unwrap();
    eprintln!("500 entity edges / 50,000 rows: {:?}", started.elapsed());
    assert_eq!(loaded.len(), 500);
    assert!(loaded.values().all(|load| matches!(load,
        graphql_activity::ActivityEdgeLoad::Found(records) if records.len() == 100
    )));
    assert_eq!(policy.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        policy.records.load(std::sync::atomic::Ordering::SeqCst),
        50_000
    );
}

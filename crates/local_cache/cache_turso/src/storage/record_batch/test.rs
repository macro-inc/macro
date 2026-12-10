use super::*;
use pollster::block_on;

fn key(value: &str) -> EntityKey<'static> {
    EntityKey(value.to_owned().into())
}

fn record(value: &str) -> Record {
    Record {
        fields: [(
            "value".into(),
            cache_core::value::CacheValue::String(value.into()),
        )]
        .into(),
    }
}

#[test]
fn batches_preserve_order_duplicates_missing_keys_and_root_across_boundaries() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("record-batches").unwrap();
        let entries: Vec<_> = (0..BATCH_SIZE * 3 + 1)
            .map(|index| {
                let typename = if index % 2 == 0 { "Thing" } else { "Other" };
                (
                    key(&format!("{typename}:{index}")),
                    record(&index.to_string()),
                )
            })
            .chain([(EntityKey::root(), record("root"))])
            .collect();
        storage.put_batch(entries.clone()).await.unwrap();
        let mut requested = entries
            .iter()
            .rev()
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>();
        requested.insert(BATCH_SIZE - 1, key("Missing:absent"));
        requested.insert(BATCH_SIZE, requested[0].clone());
        requested.push(key("Thing:1")); // Same id, different typename.
        requested.push(key("Thing:0"));
        let expected = requested
            .iter()
            .map(|key| {
                entries
                    .iter()
                    .find(|(stored, _)| stored == key)
                    .map(|(_, record)| record.clone())
            })
            .collect::<Vec<_>>();
        assert_eq!(storage.get_batch(&requested).await.unwrap(), expected);
        assert!(storage.get_batch(&[]).await.unwrap().is_empty());
        assert_eq!(
            storage.get_batch(&[EntityKey::root()]).await.unwrap(),
            vec![Some(record("root"))]
        );
    });
}

#[test]
fn batch_uses_indexed_point_lookups_in_a_large_population() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("record-batch-cost").unwrap();
        storage
            .put_batch(
                (0..10_000)
                    .map(|index| (key(&format!("Thing:{index:05}")), record("value")))
                    .collect(),
            )
            .await
            .unwrap();
        let connection = storage.connection();
        let mut statement = driver::prepare(&connection, &sql(BATCH_SIZE)).unwrap();
        let parameters = (0..BATCH_SIZE)
            .flat_map(|index| [text("Thing"), text(&format!("{:05}", index * 71))])
            .collect();
        let rows = driver::query_prepared(&mut statement, parameters).unwrap();
        assert_eq!(rows.len(), BATCH_SIZE);
        assert!(rows.iter().all(|row| matches!(&row[1], Value::Blob(_))));
        let steps = statement.metrics().vm_steps;
        assert!(
            steps < BATCH_SIZE as u64 * 100,
            "{steps} VM steps: expected indexed lookups"
        );
    });
}

#[test]
fn mail_restore_roots_and_cold_previews_use_bounded_indexed_batches() {
    use cache_core::{engine::Engine, record_selection::RecordSelection, value::CacheValue};
    use std::time::Instant;

    block_on(async {
        let selection = RecordSelection::parse(
            cache_core::meta::bundled_schema_ref(),
            "fragment EmailTrashRestoreFields on GraphqlSoupEmailThread { __typename id cacheProjection inboxVisible isSignal latestInboundMessageTs latestNonSpamMessageTs latestOutboundMessageTs mailAllPreview { __typename id } mailDraftPreview { __typename id } mailSentPreview { __typename id } }",
            "EmailTrashRestoreFields",
        ).unwrap();
        for population in [100, 200] {
            let mut storage = TursoStorage::open_in_memory("mail-restore-record-cost").unwrap();
            let mut entries = Vec::new();
            for n in 1..=population {
                let id = format!("00000000-0000-0000-0000-{n:012}");
                let mut fields = [
                    (
                        "__typename".into(),
                        CacheValue::String("GraphqlSoupEmailThread".into()),
                    ),
                    ("id".into(), CacheValue::String(id.clone())),
                    ("cacheProjection".into(), CacheValue::Null),
                    ("inboxVisible".into(), CacheValue::Bool(true)),
                    ("isSignal".into(), CacheValue::Bool(false)),
                    (
                        "latestInboundMessageTs".into(),
                        CacheValue::String("2025-01-02T00:00:00Z".into()),
                    ),
                    (
                        "latestNonSpamMessageTs".into(),
                        CacheValue::String("2025-01-03T00:00:00Z".into()),
                    ),
                    ("latestOutboundMessageTs".into(), CacheValue::Null),
                ]
                .into_iter()
                .collect::<std::collections::BTreeMap<_, _>>();
                for (field, offset) in [
                    ("mailAllPreview", 10000),
                    ("mailDraftPreview", 20000),
                    ("mailSentPreview", 30000),
                ] {
                    let preview_id = format!("00000000-0000-0000-0000-{:012}", n + offset);
                    let preview_key = key(&format!("GraphqlMailPreviewMessage:{preview_id}"));
                    fields.insert(field.into(), CacheValue::Ref(preview_key.clone()));
                    entries.push((
                        preview_key,
                        Record {
                            fields: [
                                (
                                    "__typename".into(),
                                    CacheValue::String("GraphqlMailPreviewMessage".into()),
                                ),
                                ("id".into(), CacheValue::String(preview_id)),
                            ]
                            .into(),
                        },
                    ));
                }
                entries.push((
                    key(&format!("GraphqlSoupEmailThread:{id}")),
                    Record { fields },
                ));
            }
            storage.put_batch(entries).await.unwrap();
            let root_ids = (8..40)
                .map(|n| format!("00000000-0000-0000-0000-{n:012}"))
                .collect::<Vec<_>>();
            let preview_ids = (8..40)
                .flat_map(|n| {
                    [10000, 20000, 30000]
                        .map(|offset| format!("00000000-0000-0000-0000-{:012}", n + offset))
                })
                .collect::<Vec<_>>();
            let connection = storage.connection();
            let mut total_steps = 0;
            for (typename, ids) in [
                ("GraphqlSoupEmailThread", &root_ids),
                ("GraphqlMailPreviewMessage", &preview_ids),
            ] {
                let query = sql(padded(ids.len()));
                let parameters = ids
                    .iter()
                    .flat_map(|id| [text(typename), text(id)])
                    .collect::<Vec<_>>();
                let plan = driver::query(
                    &connection,
                    &format!("EXPLAIN QUERY PLAN {}", query.as_str()),
                    parameters.clone(),
                )
                .unwrap();
                let details = plan
                    .iter()
                    .map(|row| required_text(row, 3).unwrap())
                    .collect::<Vec<_>>();
                let lookup = details
                    .iter()
                    .find(|detail| detail.contains("SEARCH r "))
                    .expect("records must use indexed seeks");
                assert!(lookup.contains("sqlite_autoindex_records_1"), "{lookup}");
                assert!(
                    lookup.contains("__typename=?") && lookup.contains("id=?"),
                    "{lookup}"
                );
                assert!(
                    !details
                        .iter()
                        .any(|detail| detail.contains("SCAN r ") || detail == &"SCAN r"),
                    "{details:?}"
                );
                let mut statement = driver::prepare(&connection, &query).unwrap();
                let rows = driver::query_prepared(&mut statement, parameters).unwrap();
                assert_eq!(rows.len(), ids.len());
                assert!(rows.iter().all(|row| matches!(&row[1], Value::Blob(_))));
                let steps = statement.metrics().vm_steps;
                assert!(
                    steps < u64::try_from(ids.len()).unwrap() * 100,
                    "{steps} VM steps for {} keys",
                    ids.len()
                );
                total_steps += steps;
                eprintln!(
                    "mail restore SQL cost: threads={population} stored_records={} type={typename} keys={} returned={} vm_steps={steps} plan={details:?}",
                    population * 4,
                    ids.len(),
                    rows.len()
                );
            }
            // The SQL probes do not warm the engine's normalized-record cache.
            // Read the full fragment with three cold preview references per root.
            let mut engine = Engine::new(storage);
            let keys = root_ids
                .iter()
                .map(|id| key(&format!("GraphqlSoupEmailThread:{id}")))
                .collect::<Vec<_>>();
            let started = Instant::now();
            let selected = engine
                .read_records_by_keys(&selection, &keys)
                .await
                .unwrap();
            let elapsed_us = started.elapsed().as_micros();
            assert_eq!(selected.value.len(), 32);
            for row in &selected.value {
                for field in ["mailAllPreview", "mailDraftPreview", "mailSentPreview"] {
                    assert!(row.record[field]["id"].is_string());
                }
            }
            eprintln!(
                "mail restore cold selection: threads={population} roots=32 preview_refs=96 returned={} two_batch_vm_steps={total_steps} elapsed_us={elapsed_us}",
                selected.value.len()
            );
        }
    });
}

#[test]
fn visible_company_preview_batch_cost_stays_constant_as_cache_grows() {
    block_on(async {
        let mut previous_steps = None;
        for count in [1_000, 2_000] {
            let mut storage = TursoStorage::open_in_memory("company-preview-cost").unwrap();
            storage
                .put_batch(
                    (0..count)
                        .map(|index| {
                            (
                                key(&format!("GraphqlSoupCrmCompany:{index}")),
                                Record {
                                    fields: [
                                        (
                                            "iconUrl".into(),
                                            cache_core::value::CacheValue::String(
                                                "https://static.example/file/logo-1".into(),
                                            ),
                                        ),
                                        (
                                            "customLogoFileId".into(),
                                            cache_core::value::CacheValue::String("logo-1".into()),
                                        ),
                                    ]
                                    .into(),
                                },
                            )
                        })
                        .collect(),
                )
                .await
                .unwrap();
            // The preview reader mounts 50 records; storage pads to 64 slots.
            let connection = storage.connection();
            let mut statement = driver::prepare(&connection, &sql(64)).unwrap();
            let parameters = (0..64)
                .flat_map(|index| {
                    [
                        text("GraphqlSoupCrmCompany"),
                        text(&if index < 50 {
                            index.to_string()
                        } else {
                            "absent".to_owned()
                        }),
                    ]
                })
                .collect();
            let started = std::time::Instant::now();
            let rows = driver::query_prepared(&mut statement, parameters).unwrap();
            let elapsed = started.elapsed();
            assert_eq!(
                rows.iter()
                    .filter(|row| matches!(&row[1], Value::Blob(_)))
                    .count(),
                50
            );
            let steps = statement.metrics().vm_steps;
            assert!(steps < 6_400, "{steps} VM steps: expected indexed lookups");
            if let Some(previous) = previous_steps {
                assert_eq!(
                    steps, previous,
                    "unseen records must not increase read work"
                );
            }
            previous_steps = Some(steps);
            println!(
                "company previews: population={count} returned=50 vm_steps={steps} elapsed={elapsed:?}"
            );
        }
    });
}

#[test]
fn calendar_occurrence_selection_batch_cost_stays_constant_as_cache_grows() {
    use cache_core::{engine::Engine, record_selection::RecordSelection, value::CacheValue};

    block_on(async {
        let selection = RecordSelection::parse(
            cache_core::meta::bundled_schema_ref(),
            "fragment CalendarOccurrenceCostFields on GraphqlCalendarOccurrence { \
                __typename id eventId linkId occurrenceKey recurrenceId isCancelled \
                overrideTitle overrideDescription overrideLocation overrideColorId overrideStatus \
                event { __typename id ownerId linkId icalUid calendarId title colorId \
                    sources { calendarId title colorId } } \
            }",
            "CalendarOccurrenceCostFields",
        )
        .unwrap();
        let mut previous_steps = None;
        for population in [200_usize, 400_usize] {
            let mut storage = TursoStorage::open_in_memory("calendar-occurrence-cost").unwrap();
            let mut entries = Vec::with_capacity(population * 2);
            for n in 0..population {
                let event_id = format!("event-{n:04}");
                let occ_id = format!("{event_id}:2026-10-05T09:00:00Z");
                let event_key = key(&format!("GraphqlCalendarEvent:{event_id}"));
                let mut source = std::collections::BTreeMap::new();
                source.insert("calendarId".into(), CacheValue::String("primary".into()));
                source.insert("title".into(), CacheValue::String("Focus".into()));
                source.insert("colorId".into(), CacheValue::String("6".into()));
                entries.push((
                    event_key.clone(),
                    Record {
                        fields: [
                            (
                                "__typename".into(),
                                CacheValue::String("GraphqlCalendarEvent".into()),
                            ),
                            ("id".into(), CacheValue::String(event_id.clone())),
                            ("ownerId".into(), CacheValue::String("user-1".into())),
                            ("linkId".into(), CacheValue::String("link-1".into())),
                            ("icalUid".into(), CacheValue::String(event_id.clone())),
                            ("calendarId".into(), CacheValue::String("primary".into())),
                            ("title".into(), CacheValue::String("Focus".into())),
                            ("colorId".into(), CacheValue::String("6".into())),
                            (
                                "sources".into(),
                                CacheValue::List(vec![CacheValue::Object(source)]),
                            ),
                        ]
                        .into(),
                    },
                ));
                entries.push((
                    key(&format!("GraphqlCalendarOccurrence:{occ_id}")),
                    Record {
                        fields: [
                            (
                                "__typename".into(),
                                CacheValue::String("GraphqlCalendarOccurrence".into()),
                            ),
                            ("id".into(), CacheValue::String(occ_id)),
                            ("eventId".into(), CacheValue::String(event_id)),
                            ("linkId".into(), CacheValue::String("link-1".into())),
                            (
                                "occurrenceKey".into(),
                                CacheValue::String("2026-10-05T09:00:00Z".into()),
                            ),
                            ("recurrenceId".into(), CacheValue::Null),
                            ("isCancelled".into(), CacheValue::Bool(false)),
                            ("overrideTitle".into(), CacheValue::Null),
                            ("overrideDescription".into(), CacheValue::Null),
                            ("overrideLocation".into(), CacheValue::Null),
                            ("overrideColorId".into(), CacheValue::String("8".into())),
                            ("overrideStatus".into(), CacheValue::Null),
                            ("event".into(), CacheValue::Ref(event_key)),
                        ]
                        .into(),
                    },
                ));
            }
            storage.put_batch(entries).await.unwrap();

            let week_occ_ids = (0..20)
                .map(|n| format!("event-{n:04}:2026-10-05T09:00:00Z"))
                .collect::<Vec<_>>();
            let week_event_ids = (0..20).map(|n| format!("event-{n:04}")).collect::<Vec<_>>();
            let connection = storage.connection();
            let mut total_steps = 0;
            for (typename, ids) in [
                ("GraphqlCalendarOccurrence", &week_occ_ids),
                ("GraphqlCalendarEvent", &week_event_ids),
            ] {
                let slots = padded(ids.len());
                let query = sql(slots);
                let plan = driver::query(
                    &connection,
                    &format!("EXPLAIN QUERY PLAN {}", query.as_str()),
                    (0..slots)
                        .flat_map(|i| {
                            [
                                text(typename),
                                text(ids.get(i).map_or("absent", String::as_str)),
                            ]
                        })
                        .collect(),
                )
                .unwrap();
                assert!(
                    plan.iter().any(|row| {
                        let detail = required_text(row, 3).unwrap();
                        detail.contains("SEARCH r ")
                            && detail.contains("sqlite_autoindex_records_1")
                    }),
                    "{plan:?}"
                );
                let mut statement = driver::prepare(&connection, &query).unwrap();
                let rows = driver::query_prepared(
                    &mut statement,
                    (0..slots)
                        .flat_map(|i| {
                            [
                                text(typename),
                                text(ids.get(i).map_or("absent", String::as_str)),
                            ]
                        })
                        .collect(),
                )
                .unwrap();
                assert_eq!(
                    rows.iter()
                        .filter(|row| matches!(&row[1], Value::Blob(_)))
                        .count(),
                    20
                );
                total_steps += statement.metrics().vm_steps;
            }
            assert!(total_steps < 6_400, "{total_steps} VM steps");
            if let Some(previous) = previous_steps {
                assert_eq!(total_steps, previous);
            }
            previous_steps = Some(total_steps);

            let mut engine = Engine::new(storage);
            let keys = week_occ_ids
                .iter()
                .map(|id| key(&format!("GraphqlCalendarOccurrence:{id}")))
                .collect::<Vec<_>>();
            let started = std::time::Instant::now();
            let selected = engine
                .read_records_by_keys(&selection, &keys)
                .await
                .unwrap();
            let elapsed = started.elapsed();
            assert_eq!(selected.value.len(), 20);
            assert_eq!(selected.value[0].record["overrideColorId"], "8");
            assert_eq!(selected.value[0].record["event"]["colorId"], "6");
            println!(
                "calendar occurrences: population={population} returned=20 two_batch_vm_steps={total_steps} elapsed={elapsed:?}"
            );
        }
    });
}

#[test]
fn corrupt_batch_payload_latches_storage_health() {
    block_on(async {
        let storage = TursoStorage::open_in_memory("record-batch-corruption").unwrap();
        driver::execute(
            &storage.connection(),
            RECORD_UPSERT,
            vec![text("Thing"), text("bad"), Value::from_blob(vec![0xff])],
        )
        .unwrap();
        let error = storage
            .get_batch(&[key("Thing:absent"), key("Thing:bad")])
            .await
            .unwrap_err();
        assert_eq!(
            error.physical_reset_reason(),
            Some(PhysicalResetReason::Codec)
        );
        let error = storage.get_batch(&[]).await.unwrap_err();
        assert_eq!(
            error.physical_reset_reason(),
            Some(PhysicalResetReason::Codec)
        );
    });
}

#[test]
fn every_batch_size_reads_through_a_few_cached_statements() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("record-batch-sizes").unwrap();
        let entries: Vec<_> = (0..BATCH_SIZE + 3)
            .map(|index| (key(&format!("Thing:{index}")), record(&index.to_string())))
            .collect();
        storage.put_batch(entries.clone()).await.unwrap();
        for _ in 0..2 {
            for count in 2..=entries.len() {
                let mut requested = entries[..count]
                    .iter()
                    .map(|(key, _)| key.clone())
                    .collect::<Vec<_>>();
                requested[count / 2] = key("Thing:absent");
                let expected = requested
                    .iter()
                    .map(|key| {
                        entries
                            .iter()
                            .find(|(stored, _)| stored == key)
                            .map(|(_, record)| record.clone())
                    })
                    .collect::<Vec<_>>();
                assert_eq!(storage.get_batch(&requested).await.unwrap(), expected);
            }
        }
        let connection = storage.connection();
        assert_eq!(
            connection.cached_texts_containing("WITH requested"),
            BATCH_SIZES.len()
        );
    });
}

#[test]
fn the_batch_statement_keeps_its_text() {
    // The text main built with `format!`, so its slow-query fingerprint holds.
    assert_eq!(
        sql(3).as_str(),
        "WITH requested(position, typename, id) AS (VALUES (0, ?, ?), (1, ?, ?), (2, ?, ?)) \
         SELECT q.position, r.value FROM requested AS q \
         LEFT JOIN records AS r ON r.__typename = q.typename AND r.id = q.id"
    );
}

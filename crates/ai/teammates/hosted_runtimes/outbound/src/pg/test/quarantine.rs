use super::*;
use hosted_runtimes_core::ports::HostScope;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn corrupt_row_does_not_abort_fleet_scans(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    let host = host(&repo, "quarantine-test", 64, 8, 3).await;
    for id in [101, 102] {
        let computer = bought(&repo, id).await;
        let mut state = computer.state;
        state.phase = Phase::Running;
        sqlx::query!(
            "UPDATE hosted_runtime SET state = $2, awake = true WHERE id = $1",
            computer.id.as_uuid(),
            serde_json::to_value(state).unwrap()
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO hosted_runtime_effect (computer_id, worker, effect, run_after) VALUES ($1, 'agents', '{"effect":"undo_agent_invite"}', $2)"#,
            computer.id.as_uuid(),
            now() + Duration::minutes(1),
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    let bad_id = Uuid::from_u128(102);
    sqlx::query!("UPDATE hosted_runtime SET name = '' WHERE id = $1", bad_id)
        .execute(&pool)
        .await
        .unwrap();

    let records = repo.list_for_team(TEAM).await.unwrap();
    assert_eq!(records.len(), 2);
    let healthy = records
        .iter()
        .find(|record| record.id().as_uuid() == Uuid::from_u128(101))
        .unwrap();
    assert!(matches!(
        healthy.healthy().unwrap().state.phase,
        Phase::Running
    ));
    let bad = records
        .iter()
        .find(|record| record.id().as_uuid() == bad_id)
        .unwrap();
    match bad {
        ComputerRecord::NeedsAttention {
            id,
            team_id,
            host_id,
            reason,
            ..
        } => {
            assert_eq!(id.as_uuid(), bad_id);
            assert_eq!(*team_id, TEAM);
            assert_eq!(*host_id, Some(host.id));
            assert_eq!(reason.to_string(), "name must contain 1..=64 characters");
        }
        ComputerRecord::Healthy(_) => panic!("an invalid name must be quarantined"),
    }
    assert_eq!(
        bad.status(0, now()).status,
        hosted_runtimes_core::models::ComputerStatusKind::NeedsAttention
    );
    assert_eq!(repo.instances_expected(host.id).await.unwrap().len(), 2);
    assert!(matches!(
        repo.get(ComputerId::new_from_uuid(bad_id)).await.unwrap(),
        Some(ComputerRecord::NeedsAttention { .. })
    ));
    let corrupt = ComputerId::new_from_uuid(bad_id);
    assert!(repo.apply(corrupt, Event::ReleaseNow, now()).await.is_err());
    let due = now() + Duration::minutes(2);
    // Quarantine stops fleet work, but taking back an agent still runs: it
    // reads only the computer's agent link.
    let effects = repo
        .lease_effects(
            EffectWorker::Agents,
            HostScope::Every,
            10,
            due,
            due + Duration::minutes(10),
        )
        .await
        .unwrap();
    let mut owners: Vec<Uuid> = effects
        .iter()
        .map(|effect| effect.computer_id.as_uuid())
        .collect();
    owners.sort();
    assert_eq!(owners, vec![Uuid::from_u128(101), bad_id]);

    for id in [bad_id, Uuid::from_u128(101)] {
        let fire_at = if id == bad_id {
            now() - Duration::minutes(1)
        } else {
            now()
        };
        sqlx::query!("INSERT INTO hosted_runtime_timer (computer_id, kind, fire_at) VALUES ($1, 'restart_due', $2)", id, fire_at).execute(&pool).await.unwrap();
    }
    let timers = repo.due_timers(HostScope::Every, due, 1).await.unwrap();
    assert_eq!(timers.len(), 1);
    assert_eq!(timers[0].computer_id.as_uuid(), Uuid::from_u128(101));

    for id in [bad_id, Uuid::from_u128(101)] {
        sqlx::query!("INSERT INTO hosted_runtime_timer (computer_id, kind, fire_at) VALUES ($1, 'daemon_missing', $2)", id, now()).execute(&pool).await.unwrap();
    }
    repo.postpone_daemon_timers(host.id, due).await.unwrap();
    let corrupt_timer = sqlx::query_scalar!("SELECT fire_at FROM hosted_runtime_timer WHERE computer_id = $1 AND kind = 'daemon_missing'", bad_id).fetch_one(&pool).await.unwrap();
    assert_eq!(corrupt_timer, now());

    // Broken lifecycle JSON must still retain the guest's ownership identity.
    sqlx::query!(
        "UPDATE hosted_runtime SET state = '{}'::jsonb, name = 'Computer 102' WHERE id = $1",
        bad_id
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.instances_expected(host.id).await.unwrap().iter().any(
        |record| matches!(record, ComputerRecord::NeedsAttention { id, .. } if *id == corrupt)
    ));
    assert_eq!(repo.list_for_team(TEAM).await.unwrap().len(), 2);
}

/// During the deploy a replica of the previous release still writes
/// macrod's names: `20261205200001_computer_daemon_state`'s temporary
/// triggers land its inserts and updates under the daemon's.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn writes_under_macrods_names_land_under_the_daemons(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    let host = host(&repo, "daemon-names", 64, 8, 3).await;

    // An update of a computer's state.
    let computer = bought(&repo, 103).await;
    let mut state = serde_json::to_value(&computer.state).unwrap();
    let fields = state.as_object_mut().unwrap();
    fields.remove("daemon_connected");
    fields.remove("daemon_misses");
    fields.insert("macrod_connected".to_owned(), serde_json::json!(true));
    fields.insert("macrod_misses".to_owned(), serde_json::json!(2));
    sqlx::query!(
        "UPDATE hosted_runtime SET state = $2 WHERE id = $1",
        computer.id.as_uuid(),
        state
    )
    .execute(&pool)
    .await
    .unwrap();
    let updated = repo
        .get(computer.id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert!(updated.state.daemon_connected);
    assert_eq!(updated.state.daemon_misses, 2);
    let stored = sqlx::query_scalar!(
        "SELECT state FROM hosted_runtime WHERE id = $1",
        computer.id.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(stored.get("macrod_connected").is_none());
    assert!(stored.get("macrod_misses").is_none());

    // An insert of a computer, with only one of macrod's keys.
    let inserted = Uuid::from_u128(104);
    sqlx::raw_sql(&format!(
        r#"
        INSERT INTO hosted_runtime
            (id, team_id, name, vcpus, memory_gib, disk_gib, catalog_entry, state,
             created_by, price_id, purchase_key, host_id, awake)
        VALUES
            ('{inserted}', '{TEAM}', 'Old', 4, 8, 100, 'standard@2026-11',
                '{{"phase": {{"phase": "stopped"}}, "macrod_misses": 1}}',
                'macro|owner@example.com', 'price_standard', 'buy-old', '{}', false)
        "#,
        host.id.into_inner(),
    ))
    .execute(&pool)
    .await
    .unwrap();
    let stored = sqlx::query_scalar!("SELECT state FROM hosted_runtime WHERE id = $1", inserted)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored["daemon_connected"], serde_json::json!(false));
    assert_eq!(stored["daemon_misses"], serde_json::json!(1));
    assert!(stored.get("macrod_misses").is_none());

    // An insert of a queued effect, then an update back to macrod's name.
    sqlx::query!(
        r#"INSERT INTO hosted_runtime_effect (computer_id, worker, effect, run_after) VALUES ($1, 'fleet', jsonb_build_object('effect', 'restart_macrod', 'host', $2::uuid), $3)"#,
        computer.id.as_uuid(),
        host.id.into_inner(),
        now(),
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(&format!(
        r#"UPDATE hosted_runtime_effect SET effect = jsonb_set(effect, '{{effect}}', '"restart_macrod"') WHERE computer_id = '{}' AND effect ->> 'effect' = 'restart_daemon'"#,
        computer.id.as_uuid(),
    ))
    .execute(&pool)
    .await
    .unwrap();
    let queued = sqlx::query_scalar!(
        "SELECT effect FROM hosted_runtime_effect WHERE computer_id = $1 AND worker = 'fleet'",
        computer.id.as_uuid(),
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let restarts: Vec<hosted_runtimes_core::lifecycle::Effect> = queued
        .into_iter()
        .filter(|effect| {
            effect["effect"] == "restart_daemon" || effect["effect"] == "restart_macrod"
        })
        .map(|effect| serde_json::from_value(effect).unwrap())
        .collect();
    assert!(matches!(
        restarts.as_slice(),
        [hosted_runtimes_core::lifecycle::Effect::RestartDaemon { .. }]
    ));
}

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn offers_use_free_sold_units(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    // 32 GB: 4 awake units, sold 3x.
    host(&repo, "capacity-test", 32, 0, 3).await;
    assert!(!sold_out(&repo, 4).await);
    for id in 1..=9 {
        bought(&repo, id).await;
    }
    assert!(!sold_out(&repo, 1).await);
    assert!(sold_out(&repo, 4).await);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reserve_skips_hosts_too_small_to_wake_the_size(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    // 31 GB, 7 reserved: 3 awake units, sold 3x. An XL needs 4 awake units.
    let small = host(&repo, "runtime-dev-1", 31, 7, 3).await;
    let mut xl = standard(1);
    xl.resources.memory_gib = MemoryGib::new(32);

    assert!(matches!(
        repo.reserve(xl.clone(), now(), now() + Duration::minutes(15))
            .await,
        Err(ReserveError::SoldOut)
    ));

    // 40 GB: 5 awake units, sold once. It runs the XL though it has less
    // sold capacity left than the small host.
    let large = host(&repo, "capacity-test", 40, 0, 1).await;
    assert_eq!(reserve(&repo, xl).await.host, large.id);
    assert_ne!(small.id, large.id);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_purchases_share_the_sold_unit_limit(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    host(&repo, "capacity-test", 24, 0, 3).await;
    let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(4));
    let mut purchases = Vec::new();
    for id in [1, 2, 3, 4] {
        let repo = repo.clone();
        let barrier = barrier.clone();
        purchases.push(tokio::spawn(async move {
            // Three units each against nine sold units.
            let mut request = standard(id);
            request.resources.memory_gib = hosted_runtimes_core::spec::MemoryGib::new(24);
            barrier.wait().await;
            repo.reserve(request, now(), now() + Duration::minutes(15))
                .await
        }));
    }
    let mut accepted = 0;
    for purchase in purchases {
        match purchase.await.unwrap() {
            Ok(_) => accepted += 1,
            Err(ReserveError::SoldOut) => {}
            Err(error) => panic!("unexpected reservation error: {error:?}"),
        }
    }
    assert_eq!(accepted, 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn allocation_counts_what_reserve_counts(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    // 24 GB: 3 awake units, sold 3x.
    let host = host(&repo, "capacity-test", 24, 0, 3).await;

    // Awaiting its charge.
    reserve(&repo, standard(1)).await;
    // Bought.
    bought(&repo, 2).await;
    // Bought and two units.
    let mut large = standard(3);
    large.resources.memory_gib = MemoryGib::new(16);
    let large = reserve(&repo, large).await;
    repo.convert_reservation(large.id, now())
        .await
        .unwrap()
        .unwrap();
    // Dropped before it was converted.
    let refused = reserve(&repo, standard(4)).await;
    assert!(repo.delete_reservation(refused.id).await.unwrap());
    // Released.
    let released = bought(&repo, 5).await.id;
    changed(&repo, released, Event::ReleaseNow, now()).await;

    assert_eq!(
        repo.allocation().await.unwrap(),
        vec![HostAllocation {
            host,
            sold_units: 4,
            vcpus: 12,
            memory_gib: 32,
            disk_gib: 300,
            pool: hosted_runtimes_core::overcommit::StoragePool::NotMeasured,
            // `host` sets the freshness so reports never go stale.
            pool_limits: hosted_runtimes_core::overcommit::PoolLimits::new(
                hosted_runtimes_core::overcommit::Percent::new(85),
                Duration::seconds(2_000_000_000),
            )
            .unwrap(),
        }]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pending_reservation_counts_toward_allocation(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    let host = host(&repo, "capacity-test", 24, 0, 3).await;

    reserve(&repo, standard(1)).await;

    assert_eq!(
        repo.allocation().await.unwrap(),
        vec![HostAllocation {
            host,
            sold_units: 1,
            vcpus: 4,
            memory_gib: 8,
            disk_gib: 100,
            pool: hosted_runtimes_core::overcommit::StoragePool::NotMeasured,
            // `host` sets the freshness so reports never go stale.
            pool_limits: hosted_runtimes_core::overcommit::PoolLimits::new(
                hosted_runtimes_core::overcommit::Percent::new(85),
                Duration::seconds(2_000_000_000),
            )
            .unwrap(),
        }]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reserve_passes_over_a_host_whose_storage_pool_is_above_its_ceiling(pool: PgPool) {
    use hosted_runtimes_core::overcommit::{PoolReading, StoragePool};
    use hosted_runtimes_core::ports::OvercommitRepo;

    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    // 40 GB sold once: 5 units, more left than the other host's 3, so
    // purchases go to it while its pool lets them.
    let roomy = host(&repo, "capacity-roomy", 40, 0, 1).await;
    let other = host(&repo, "capacity-other", 24, 0, 1).await;

    // Above the default 85 % ceiling: passed over.
    repo.record_pool_report(
        roomy.id,
        StoragePool::Measured(PoolReading {
            used_bytes: 860,
            total_bytes: 1000,
            measured_at: now(),
        }),
    )
    .await
    .unwrap();
    assert_eq!(reserve(&repo, standard(1)).await.host, other.id);

    // At the ceiling: placed.
    repo.record_pool_report(
        roomy.id,
        StoragePool::Measured(PoolReading {
            used_bytes: 850,
            total_bytes: 1000,
            measured_at: now(),
        }),
    )
    .await
    .unwrap();
    assert_eq!(reserve(&repo, standard(2)).await.host, roomy.id);

    // An agent that does not measure its pool clears the reading and is
    // never refused for it.
    repo.record_pool_report(roomy.id, StoragePool::NotMeasured)
        .await
        .unwrap();
    assert_eq!(reserve(&repo, standard(3)).await.host, roomy.id);

    // A reading older than the host's memory report freshness refuses, even
    // of an empty pool.
    sqlx::query!(
        "UPDATE hosted_runtime_host SET memory_report_freshness_seconds = 30 WHERE id = $1",
        roomy.id.into_inner(),
    )
    .execute(&repo.pool)
    .await
    .unwrap();
    repo.record_pool_report(
        roomy.id,
        StoragePool::Measured(PoolReading {
            used_bytes: 0,
            total_bytes: 1000,
            measured_at: now() - Duration::seconds(31),
        }),
    )
    .await
    .unwrap();
    assert_eq!(reserve(&repo, standard(4)).await.host, other.id);

    // With the other host's pool full too, nothing is sold.
    repo.record_pool_report(
        other.id,
        StoragePool::Measured(PoolReading {
            used_bytes: 990,
            total_bytes: 1000,
            measured_at: now(),
        }),
    )
    .await
    .unwrap();
    assert!(sold_out(&repo, 1).await);
    assert!(matches!(
        repo.reserve(standard(5), now(), now() + Duration::minutes(15))
            .await,
        Err(ReserveError::SoldOut)
    ));
}

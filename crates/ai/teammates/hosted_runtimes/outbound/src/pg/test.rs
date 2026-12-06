use hosted_runtimes_core::ports::HostScope;
mod quarantine;
mod redeploy;

mod agents;
mod boot;
mod effect_signals;
mod guests;
mod host_admin;
mod host_scope;
mod overcommit;
mod overcommit_scenario;
mod release_channels;
mod search;
mod usage;

use chrono::{Duration, TimeZone};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;

use super::*;
use hosted_runtimes_core::lifecycle::TimerKind;
use hosted_runtimes_core::lifecycle::{Phase, Rejected};
use hosted_runtimes_core::models::{ComputerName, PurchaseKey};
use hosted_runtimes_core::spec::{DiskGib, MemoryGib, Vcpus};

const TEAM: Uuid = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_00aa);

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 4, 12, 0, 0).unwrap()
}

async fn insert_team(pool: &PgPool) {
    let macro_user_id = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0011);
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, 'owner@example.com', 'owner@example.com', 'stripe_owner')
        "#,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ('macro|owner@example.com', 'owner@example.com', $1)"#,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Computers', 'macro|owner@example.com')",
        TEAM,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// A purchase of a standard computer, keyed `buy-{id}`.
fn standard(id: u128) -> NewReservation {
    NewReservation {
        id: ComputerId::new_from_uuid(Uuid::from_u128(id)),
        team_id: TEAM,
        purchase_key: PurchaseKey::try_new(format!("buy-{id}")).unwrap(),
        name: ComputerName::try_new(&format!("Computer {id}")).unwrap(),
        resources: hosted_runtimes_core::spec::ComputerResources {
            vcpus: hosted_runtimes_core::spec::Vcpus::new(4),
            memory_gib: hosted_runtimes_core::spec::MemoryGib::new(8),
            disk_gib: hosted_runtimes_core::spec::DiskGib::new(100),
        },
        catalog_entry: hosted_runtimes_core::spec::CatalogEntryId::try_new(
            "standard@2026-11".to_owned(),
        )
        .unwrap(),
        created_by: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
        provision_traceparent: None,
        agent: None,
    }
}

async fn reserve(repo: &PgComputerRepo, purchase: NewReservation) -> Reservation {
    match repo
        .reserve(purchase, now(), now() + Duration::minutes(15))
        .await
        .unwrap()
    {
        Reserved::New(reservation) => reservation,
        other => panic!("expected a new reservation, got {other:?}"),
    }
}

/// Reserve and convert a standard computer.
async fn bought(repo: &PgComputerRepo, id: u128) -> Computer {
    let reservation = reserve(repo, standard(id)).await;
    repo.convert_reservation(reservation.id, now())
        .await
        .unwrap()
        .unwrap()
}

async fn changed(
    repo: &PgComputerRepo,
    id: ComputerId,
    event: Event,
    at: DateTime<Utc>,
) -> Computer {
    match repo.apply(id, event, at).await.unwrap().unwrap() {
        Applied::Changed(computer) => *computer,
        Applied::Rejected(rejected) => panic!("rejected: {rejected:?}"),
    }
}

/// Whether no host can sell a computer of `units`, from what `allocation` reports.
async fn sold_out(repo: &PgComputerRepo, units: u32) -> bool {
    let hosts = repo.allocation().await.unwrap();
    hosted_runtimes_core::models::place(&hosts, units, now())
        .host
        .is_none()
}

/// A 16-vCPU host of `memory_gb` whose capacity is counted in units alone:
/// `(memory_gb - reserve_gb) / 8` awake, `oversell_factor` sold per awake
/// one, CPU never the scarcer, and a memory report that stays fresh and never
/// fills, so live memory never refuses. Overcommit's own tests set the rest.
async fn host(
    repo: &PgComputerRepo,
    name: &str,
    memory_gb: u32,
    reserve_gb: u32,
    oversell_factor: u32,
) -> Host {
    let registration = || HostRegistration {
        name: hosted_runtimes_core::models::HostName::try_new(name).unwrap(),
        vcpus: 16,
        memory_gb,
    };
    let host = repo.register_host(registration()).await.unwrap();
    sqlx::query!(
        r#"
        UPDATE hosted_runtime_host
        SET cpu_allocation_percent = 100000, ram_allocation_percent = 100, reserved_vcpus = 0,
            reserved_memory_gib = $2, oversell_factor = $3, memory_low_watermark_percent = 98,
            memory_high_watermark_percent = 99, memory_hard_ceiling_percent = 100,
            start_resident_memory_mib = 0, memory_report_freshness_seconds = 2000000000,
            resident_memory_mib = 0, memory_reported_at = $4
        WHERE id = $1
        "#,
        host.id.into_inner(),
        i32::try_from(reserve_gb).unwrap(),
        i32::try_from(oversell_factor).unwrap(),
        now(),
    )
    .execute(&repo.pool)
    .await
    .unwrap();
    // Registration recomputes the units from the row.
    repo.register_host(registration()).await.unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reserve_holds_sold_units_until_the_host_is_sold_out(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    // 31 GB, 7 reserved: 3 awake units, sold 3x.
    let host = host(&repo, "runtime-dev-1", 31, 7, 3).await;
    assert_eq!(
        (host.awake_capacity_units, host.sold_capacity_units),
        (3, 9)
    );

    for id in 1..=4 {
        bought(&repo, id).await;
    }
    for id in 5..=9 {
        reserve(&repo, standard(id)).await;
    }
    let tenth = repo
        .reserve(standard(10), now(), now() + Duration::minutes(15))
        .await;

    assert!(matches!(tenth, Err(ReserveError::SoldOut)));
    assert!(sold_out(&repo, 1).await);
    // Expired reservations still hold capacity: one may yet settle as
    // charged and become a computer.
    assert!(matches!(
        repo.reserve(
            standard(10),
            now() + Duration::minutes(16),
            now() + Duration::minutes(31)
        )
        .await,
        Err(ReserveError::SoldOut)
    ));
}

/// Edge case (a), storage side: a purchase key finds its reservation while
/// the charge is confirmed, and the computer once it is converted.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_reused_purchase_key_finds_its_reservation_then_its_computer(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    host(&repo, "runtime-dev-1", 31, 7, 3).await;
    let reservation = reserve(&repo, standard(1)).await;

    let retry = NewReservation {
        id: ComputerId::new_from_uuid(Uuid::from_u128(2)),
        ..standard(1)
    };
    let pending = repo
        .reserve(retry.clone(), now(), now() + Duration::minutes(15))
        .await
        .unwrap();
    assert_eq!(pending, Reserved::Pending(reservation.clone()));

    repo.convert_reservation(reservation.id, now())
        .await
        .unwrap()
        .unwrap();
    let Reserved::Purchased(record) = repo
        .reserve(retry, now(), now() + Duration::minutes(15))
        .await
        .unwrap()
    else {
        panic!("expected the purchased computer");
    };
    assert_eq!(record.id(), reservation.id);
    assert!(repo.team_reservations(TEAM).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn converting_a_reservation_inserts_the_computer_and_its_creation_once(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    let host = host(&repo, "runtime-dev-1", 31, 7, 3).await;
    let reservation = reserve(&repo, standard(1)).await;
    assert_eq!(
        repo.reservation(reservation.id).await.unwrap(),
        Some(reservation.clone())
    );
    assert_eq!(
        repo.reservations_created_before(now(), 10).await.unwrap(),
        vec![reservation.clone()]
    );
    assert!(repo.instances_expected(host.id).await.unwrap().is_empty());

    let computer = repo
        .convert_reservation(reservation.id, now())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        repo.convert_reservation(reservation.id, now())
            .await
            .unwrap(),
        None
    );

    assert_eq!(computer.state.phase, Phase::Provisioning { start: true });
    // Billed replicas still running during the rollout read it as comped.
    let stored_row = sqlx::query!(
        r#"SELECT price_id, comp_reason, state->'billing'->>'billing' AS billing FROM hosted_runtime WHERE id = $1"#,
        reservation.id.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (
            stored_row.price_id,
            stored_row.comp_reason,
            stored_row.billing
        ),
        (None, Some("free".to_owned()), Some("comped".to_owned()))
    );
    assert_eq!(computer.host, host.id);
    let stored = repo
        .get(reservation.id)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(stored, computer);
    let effects = repo
        .lease_effects(
            EffectWorker::Fleet,
            HostScope::Every,
            10,
            now(),
            now() + Duration::minutes(1),
        )
        .await
        .unwrap();
    assert_eq!(
        effects
            .iter()
            .map(|pending| pending.effect.clone())
            .collect::<Vec<_>>(),
        vec![Effect::Create {
            host: host.id,
            start: true,
            generation: hosted_runtimes_core::enrollment::EnrollmentGeneration::new(1),
        }]
    );
    assert_eq!(repo.instances_expected(host.id).await.unwrap().len(), 1);
    assert!(repo.reservation(reservation.id).await.unwrap().is_none());
    let row = sqlx::query!(
        r#"SELECT purchase_key, awake, enrollment_generation FROM hosted_runtime WHERE id = $1"#,
        reservation.id.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.purchase_key, "buy-1");
    assert!(row.awake);
    assert_eq!(row.enrollment_generation, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deleted_reservation_frees_its_capacity(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    host(&repo, "tiny", 15, 7, 1).await;
    let reservation = reserve(&repo, standard(1)).await;
    assert!(matches!(
        repo.reserve(standard(2), now(), now() + Duration::minutes(15))
            .await,
        Err(ReserveError::SoldOut)
    ));

    assert!(repo.delete_reservation(reservation.id).await.unwrap());
    assert!(!repo.delete_reservation(reservation.id).await.unwrap());

    reserve(&repo, standard(2)).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn apply_stores_state_effects_and_timers_and_wakes_only_with_room(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    let host = host(&repo, "small", 15, 7, 2).await;
    assert_eq!(host.awake_capacity_units, 1);

    let first = bought(&repo, 1).await;
    let second = bought(&repo, 2).await;

    assert_eq!(first.state.phase, Phase::Provisioning { start: true });
    assert_eq!(second.state.phase, Phase::Provisioning { start: false });
    let mut leased = repo
        .lease_effects(
            EffectWorker::Fleet,
            HostScope::Every,
            10,
            now(),
            now() + Duration::minutes(1),
        )
        .await
        .unwrap();
    leased.sort_by_key(|pending| pending.computer_id.as_uuid());
    assert_eq!(
        leased
            .iter()
            .map(|pending| (pending.computer_id, pending.effect.clone()))
            .collect::<Vec<_>>(),
        vec![
            (
                first.id,
                Effect::Create {
                    host: host.id,
                    start: true,
                    generation: hosted_runtimes_core::enrollment::EnrollmentGeneration::new(1),
                }
            ),
            (
                second.id,
                Effect::Create {
                    host: host.id,
                    start: false,
                    generation: hosted_runtimes_core::enrollment::EnrollmentGeneration::new(1),
                }
            ),
        ]
    );
    // Leased effects stay hidden until their lease runs out.
    assert_eq!(
        repo.lease_effects(
            EffectWorker::Fleet,
            HostScope::Every,
            10,
            now(),
            now() + Duration::minutes(1)
        )
        .await
        .unwrap(),
        vec![]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_computers_effects_run_one_at_a_time_in_order(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    host(&repo, "runtime-dev-1", 31, 7, 3).await;
    let id = bought(&repo, 1).await.id;
    changed(&repo, id, Event::InstanceStarted, now()).await;
    changed(&repo, id, Event::MacrodConnected, now()).await;
    changed(&repo, id, Event::PowerOff, now()).await;
    changed(&repo, id, Event::PowerOn, now()).await;

    let first = repo
        .lease_effects(
            EffectWorker::Fleet,
            HostScope::Every,
            10,
            now(),
            now() + Duration::minutes(1),
        )
        .await
        .unwrap();
    assert_eq!(first.len(), 1);
    assert!(matches!(first[0].effect, Effect::Create { .. }));
    repo.complete_effect(first[0].id).await.unwrap();

    let second = repo
        .lease_effects(
            EffectWorker::Fleet,
            HostScope::Every,
            10,
            now(),
            now() + Duration::minutes(1),
        )
        .await
        .unwrap();
    assert_eq!(second.len(), 1);
    // The first connection told the buyer setup finished.
    assert_eq!(
        second[0].effect,
        Effect::NotifySetup {
            outcome: hosted_runtimes_core::lifecycle::SetupOutcome::Ready,
        }
    );
    repo.complete_effect(second[0].id).await.unwrap();

    let third = repo
        .lease_effects(
            EffectWorker::Fleet,
            HostScope::Every,
            10,
            now(),
            now() + Duration::minutes(1),
        )
        .await
        .unwrap();
    assert_eq!(third.len(), 1);
    assert!(matches!(third[0].effect, Effect::Stop { .. }));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_replaced_timer_does_not_fire(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    host(&repo, "runtime-dev-1", 31, 7, 3).await;
    let id = bought(&repo, 1).await.id;
    changed(&repo, id, Event::InstanceStarted, now()).await;
    let due = repo
        .due_timers(HostScope::Every, now() + Duration::hours(1), 10)
        .await
        .unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].kind, TimerKind::DaemonMissing);

    let mut stale = due[0].clone();
    stale.fire_at -= Duration::seconds(1);
    assert_eq!(repo.fire_timer(stale, None, now()).await.unwrap(), None);

    let crashed = repo
        .fire_timer(due[0].clone(), None, now() + Duration::hours(1))
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        crashed.state.phase,
        Phase::Crashed { retry: Some(_), .. }
    ));
    assert_eq!(repo.list_for_team(TEAM).await.unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_released_computer_frees_its_units_and_leaves_the_team_list(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    let host = host(&repo, "tiny", 15, 7, 1).await;
    let id = bought(&repo, 1).await.id;
    assert!(matches!(
        repo.reserve(standard(2), now(), now() + Duration::minutes(15))
            .await,
        Err(ReserveError::SoldOut)
    ));

    let released = changed(&repo, id, Event::ReleaseNow, now()).await;

    assert_eq!(released.state.phase, Phase::Destroying);
    assert!(repo.list_for_team(TEAM).await.unwrap().is_empty());
    assert!(repo.instances_expected(host.id).await.unwrap().is_empty());
    reserve(&repo, standard(2)).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_rejected_request_writes_nothing(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "runtime-dev-1", 31, 7, 3).await;
    let id = bought(&repo, 1).await.id;
    let version = sqlx::query_scalar!(
        "SELECT version FROM hosted_runtime WHERE id = $1",
        id.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(
        repo.apply(id, Event::OperatorRetry, now()).await.unwrap(),
        Some(Applied::Rejected(Rejected::NotFailed))
    );

    assert_eq!(
        sqlx::query_scalar!(
            "SELECT version FROM hosted_runtime WHERE id = $1",
            id.as_uuid()
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        version
    );
}

/// Edge case (c), storage side: a team row deleted after its computers
/// were released leaves their rows for the release effects to finish.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_a_team_keeps_its_released_computers_for_their_effects(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "runtime-dev-1", 31, 7, 3).await;
    let id = bought(&repo, 1).await.id;
    let pending = reserve(&repo, standard(2)).await;

    hosted_runtimes_core::service::TeamComputerRelease::new(
        repo.clone(),
        hosted_runtimes_core::service::SystemClock,
    )
    .release_team(TEAM)
    .await
    .unwrap();
    sqlx::query!("DELETE FROM team WHERE id = $1", TEAM)
        .execute(&pool)
        .await
        .unwrap();

    let effects = sqlx::query_scalar!(
        r#"SELECT effect->>'effect' AS "effect!" FROM hosted_runtime_effect WHERE computer_id = $1 ORDER BY id"#,
        id.as_uuid()
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(effects, vec!["create", "destroy", "revoke_harness"]);
    assert!(repo.reservation(pending.id).await.unwrap().is_none());
    assert!(repo.get(id).await.unwrap().is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn capacity_counts_recorded_resources(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    host(&repo, "resource-host", 24, 0, 1).await;
    let mut purchase = standard(50);
    purchase.resources = ComputerResources {
        vcpus: Vcpus::new(6),
        memory_gib: MemoryGib::new(12),
        disk_gib: DiskGib::new(150),
    };
    let reservation = reserve(&repo, purchase).await;
    let stored = repo
        .convert_reservation(reservation.id, now())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        stored.resources,
        ComputerResources {
            vcpus: Vcpus::new(6),
            memory_gib: MemoryGib::new(12),
            disk_gib: DiskGib::new(150)
        }
    );
    assert_eq!(stored.catalog_entry.as_str(), "standard@2026-11");
    assert!(!sold_out(&repo, 1).await);
    assert!(sold_out(&repo, 2).await);
    reserve(&repo, standard(51)).await;
    assert!(matches!(
        repo.reserve(standard(52), now(), now() + Duration::minutes(15))
            .await,
        Err(ReserveError::SoldOut)
    ));
}

/// Should-fix S4: a buyer can delete their account. The computer and the
/// reservation keep the buyer's id for attribution, with no foreign key.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_the_buyer_keeps_computers_and_reservations(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "reference-host", 24, 0, 1).await;
    let buyer_macro_user = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0022);
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'buyer@example.com', 'buyer@example.com', 'stripe_buyer')",
        buyer_macro_user,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ('macro|buyer@example.com', 'buyer@example.com', $1)"#,
        buyer_macro_user,
    )
    .execute(&pool)
    .await
    .unwrap();
    let buyer = MacroUserIdStr::try_from("macro|buyer@example.com".to_owned()).unwrap();
    let reservation = reserve(
        &repo,
        NewReservation {
            created_by: buyer.clone(),
            ..standard(70)
        },
    )
    .await;
    let computer = repo
        .convert_reservation(reservation.id, now())
        .await
        .unwrap()
        .unwrap();
    let pending = reserve(
        &repo,
        NewReservation {
            created_by: buyer,
            ..standard(71)
        },
    )
    .await;
    sqlx::query!(r#"DELETE FROM "User" WHERE id = 'macro|buyer@example.com'"#)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        repo.get(computer.id).await.unwrap().unwrap().id(),
        computer.id
    );
    assert_eq!(
        repo.reservation(pending.id)
            .await
            .unwrap()
            .unwrap()
            .created_by
            .as_ref(),
        "macro|buyer@example.com"
    );
}

mod enrollment;

mod capacity;
mod image_catalog;
mod image_upgrades;
mod moves;
mod runtime_updates;
mod waiting;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn fleet_attachment_tracks_host_heartbeat_freshness(pool: PgPool) {
    use hosted_runtimes_core::models::{FleetAttachment, HOST_HEARTBEAT_FRESHNESS};
    use hosted_runtimes_core::ports::FleetAttachmentSource;
    let repo = PgComputerRepo::new(pool);
    assert_eq!(
        repo.attachment(now()).await.unwrap(),
        FleetAttachment::Detached
    );
    let host = host(&repo, "heartbeat-test", 32, 8, 2).await;
    assert_eq!(
        repo.attachment(Utc::now()).await.unwrap(),
        FleetAttachment::Attached
    );
    repo.heartbeat_host(host.id, now()).await.unwrap();
    assert_eq!(
        repo.attachment(now() + HOST_HEARTBEAT_FRESHNESS - Duration::milliseconds(1))
            .await
            .unwrap(),
        FleetAttachment::Attached
    );
    assert_eq!(
        repo.attachment(now() + HOST_HEARTBEAT_FRESHNESS)
            .await
            .unwrap(),
        FleetAttachment::Detached
    );
    repo.heartbeat_host(host.id, now() + HOST_HEARTBEAT_FRESHNESS)
        .await
        .unwrap();
    assert_eq!(
        repo.attachment(now() + HOST_HEARTBEAT_FRESHNESS)
            .await
            .unwrap(),
        FleetAttachment::Attached
    );
}

/// Awake computers are those awake with a harness; the sign-in refresh
/// visits a person's only, as an agent teammate's runs no harnessd.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn awake_computers_are_those_awake_with_a_harness(pool: PgPool) {
    insert_team(&pool).await;
    sqlx::raw_sql(
        r#"
        INSERT INTO hosted_runtime_host (id, name, awake_capacity_units, sold_capacity_units)
        VALUES ('00000000-0000-7000-8000-00000000b0b0', 'awake-host', 9, 9);
        INSERT INTO harnesses (id, name, owner_user_id, created_by, computer_id)
        VALUES
            ('00000000-0000-7000-8000-0000000000a1', 'Awake', 'macro|owner@example.com',
                'macro|owner@example.com', '00000000-0000-7000-8000-0000000000c1'),
            ('00000000-0000-7000-8000-0000000000a2', 'Asleep', 'macro|owner@example.com',
                'macro|owner@example.com', '00000000-0000-7000-8000-0000000000c2'),
            ('00000000-0000-7000-8000-0000000000a4', 'Agent', 'macro|owner@example.com',
                'macro|owner@example.com', '00000000-0000-7000-8000-0000000000c4');
        INSERT INTO hosted_runtime
            (id, team_id, name, vcpus, memory_gib, disk_gib, catalog_entry, state,
             created_by, price_id, purchase_key, host_id, awake, harness_id)
        VALUES
            ('00000000-0000-7000-8000-0000000000c1', '00000000-0000-7000-8000-0000000000aa',
                'Awake', 4, 8, 100, 'standard@2026-11', '{}',
                'macro|owner@example.com', 'price_standard', 'buy-1',
                '00000000-0000-7000-8000-00000000b0b0', true,
                '00000000-0000-7000-8000-0000000000a1'),
            ('00000000-0000-7000-8000-0000000000c2', '00000000-0000-7000-8000-0000000000aa',
                'Asleep', 4, 8, 100, 'standard@2026-11', '{}',
                'macro|owner@example.com', 'price_standard', 'buy-2',
                '00000000-0000-7000-8000-00000000b0b0', false,
                '00000000-0000-7000-8000-0000000000a2'),
            ('00000000-0000-7000-8000-0000000000c3', '00000000-0000-7000-8000-0000000000aa',
                'Unenrolled', 4, 8, 100, 'standard@2026-11', '{}',
                'macro|owner@example.com', 'price_standard', 'buy-3',
                '00000000-0000-7000-8000-00000000b0b0', true, NULL);
        INSERT INTO hosted_runtime
            (id, team_id, name, vcpus, memory_gib, disk_gib, catalog_entry, state,
             created_by, price_id, purchase_key, host_id, awake, harness_id, agent_user_id)
        VALUES
            ('00000000-0000-7000-8000-0000000000c4', '00000000-0000-7000-8000-0000000000aa',
                'Agent', 4, 8, 100, 'standard@2026-11', '{}',
                'macro|owner@example.com', 'price_standard', 'buy-4',
                '00000000-0000-7000-8000-00000000b0b0', true,
                '00000000-0000-7000-8000-0000000000a4', 'macro|owner@example.com');
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgComputerRepo::new(pool);

    let mut awake = repo.awake_computers().await.unwrap();
    awake.sort_by_key(|(_, computer)| computer.as_uuid());
    assert_eq!(
        awake,
        vec![
            (
                HarnessId::new_from_uuid(Uuid::from_u128(
                    0x0000_0000_0000_7000_8000_0000_0000_00a1
                )),
                ComputerId::new_from_uuid(Uuid::from_u128(
                    0x0000_0000_0000_7000_8000_0000_0000_00c1
                )),
            ),
            (
                HarnessId::new_from_uuid(Uuid::from_u128(
                    0x0000_0000_0000_7000_8000_0000_0000_00a4
                )),
                ComputerId::new_from_uuid(Uuid::from_u128(
                    0x0000_0000_0000_7000_8000_0000_0000_00c4
                )),
            ),
        ]
    );
    assert_eq!(
        repo.awake_person_computers().await.unwrap(),
        vec![(
            HarnessId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_00a1)),
            ComputerId::new_from_uuid(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_00c1)),
        )]
    );
}

/// The backfill records each computer's live harness where none is, keeps
/// a recorded one, skips a released one, and changes nothing when rerun.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_harness_backfill_records_each_computers_live_harness(pool: PgPool) {
    let backfill = include_str!(
        "../../../../../../macro_db/macro_db_client/migrations/20261206000000_hosted_runtime_harness_backfill.sql"
    );
    sqlx::raw_sql(
        r#"
        INSERT INTO hosted_runtime_host (id, name, awake_capacity_units, sold_capacity_units)
        VALUES ('00000000-0000-7000-8000-00000000b0b0', 'backfill-host', 9, 9);
        INSERT INTO hosted_runtime
            (id, team_id, name, vcpus, memory_gib, disk_gib, catalog_entry, state,
             created_by, price_id, purchase_key, host_id, awake, harness_id)
        VALUES
            ('00000000-0000-7000-8000-0000000000c1', '00000000-0000-7000-8000-0000000000aa',
                'Cut over', 4, 8, 100, 'standard@2026-11', '{}',
                'macro|owner@example.com', 'price_standard', 'buy-1',
                '00000000-0000-7000-8000-00000000b0b0', true, NULL),
            ('00000000-0000-7000-8000-0000000000c2', '00000000-0000-7000-8000-0000000000aa',
                'Recorded', 4, 8, 100, 'standard@2026-11', '{}',
                'macro|owner@example.com', 'price_standard', 'buy-2',
                '00000000-0000-7000-8000-00000000b0b0', true, NULL),
            ('00000000-0000-7000-8000-0000000000c3', '00000000-0000-7000-8000-0000000000aa',
                'Released', 4, 8, 100, 'standard@2026-11', '{}',
                'macro|owner@example.com', 'price_standard', 'buy-3',
                '00000000-0000-7000-8000-00000000b0b0', true, NULL);
        INSERT INTO harnesses (id, name, owner_user_id, created_by, computer_id, deleted_at)
        VALUES
            ('00000000-0000-7000-8000-0000000000a1', 'Cut over', 'macro|owner@example.com',
                'macro|owner@example.com', '00000000-0000-7000-8000-0000000000c1', NULL),
            ('00000000-0000-7000-8000-0000000000a2', 'Recorded', 'macro|owner@example.com',
                'macro|owner@example.com', '00000000-0000-7000-8000-0000000000c2', NULL),
            ('00000000-0000-7000-8000-0000000000a3', 'Released', 'macro|owner@example.com',
                'macro|owner@example.com', '00000000-0000-7000-8000-0000000000c3', now());
        UPDATE hosted_runtime SET harness_id = '00000000-0000-7000-8000-0000000000a2'
        WHERE id = '00000000-0000-7000-8000-0000000000c2';
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let recorded =
        || sqlx::query!("SELECT id, harness_id FROM hosted_runtime ORDER BY id").fetch_all(&pool);

    for _ in 0..2 {
        sqlx::raw_sql(backfill).execute(&pool).await.unwrap();
        let rows: Vec<(Uuid, Option<Uuid>)> = recorded()
            .await
            .unwrap()
            .into_iter()
            .map(|row| (row.id, row.harness_id))
            .collect();
        assert_eq!(
            rows,
            vec![
                (
                    Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_00c1),
                    Some(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_00a1)),
                ),
                (
                    Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_00c2),
                    Some(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_00a2)),
                ),
                (
                    Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_00c3),
                    None
                ),
            ]
        );
    }
}

/// A pool timeout reaches the domain as unavailable storage, which the
/// passes skip quietly; any other database error is still a failure.
#[test]
fn only_a_pool_timeout_is_unavailable_storage() {
    let timed_out = hosted_runtimes_core::service::ComputerError::Internal(
        rootcause::Report::new(PgComputerError::from(sqlx::Error::PoolTimedOut)).into_dynamic(),
    );
    let missing = hosted_runtimes_core::service::ComputerError::Internal(
        rootcause::Report::new(PgComputerError::from(sqlx::Error::RowNotFound)).into_dynamic(),
    );

    assert!(timed_out.is_storage_unavailable());
    assert!(!missing.is_storage_unavailable());
}

/// A guest's first install is recorded as what the computer runs (bundle
/// and release) only while it records nothing: an update's outcome is never
/// overwritten. A new image makes it unknown again.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_first_runtime_is_recorded_only_while_the_computer_records_none(pool: PgPool) {
    use hosted_runtimes_core::computer_admin::ComputerRuntimeVersions;
    use hosted_runtimes_core::runtime_update::{BundleIdentity, RunningRuntime};

    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "runtime-dev-1", 31, 7, 3).await;
    let computer = bought(&repo, 1).await;
    let installed = |commit: char, release: u64| RunningRuntime {
        bundle: BundleIdentity {
            commit: commit.to_string().repeat(40),
            digest: "b".repeat(64),
        },
        release: Some(semver::Version::new(4, 0, release)),
    };

    assert!(
        repo.record_first_runtime(computer.id, &installed('a', 31))
            .await
            .unwrap()
    );
    assert_eq!(
        repo.running_runtime(computer.id).await.unwrap(),
        Some(installed('a', 31))
    );

    assert!(
        !repo
            .record_first_runtime(computer.id, &installed('c', 32))
            .await
            .unwrap()
    );
    assert_eq!(
        repo.running_runtime(computer.id).await.unwrap(),
        Some(installed('a', 31))
    );

    repo.record_image(
        computer.id,
        &hosted_runtimes_core::image::GuestImage::try_new("macro-box-agent/2026-12-06a").unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(repo.running_runtime(computer.id).await.unwrap(), None);
}

/// While the previous release still runs, its writes of the release or the
/// image (which never name the bundle) make what the computer runs unknown
/// rather than leave the old bundle standing; the new writes keep theirs.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_of_the_release_without_the_bundle_makes_it_unknown(pool: PgPool) {
    use hosted_runtimes_core::computer_admin::ComputerRuntimeVersions;
    use hosted_runtimes_core::runtime_update::{BundleIdentity, RunningRuntime};

    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "runtime-dev-1", 31, 7, 3).await;
    let computer = bought(&repo, 1).await;
    let installed = RunningRuntime {
        bundle: BundleIdentity {
            commit: "a".repeat(40),
            digest: "b".repeat(64),
        },
        release: Some(semver::Version::new(4, 0, 31)),
    };
    let previous_release_write = |sql: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(sql)
                .bind(computer.id.as_uuid())
                .execute(&pool)
                .await
                .unwrap();
        }
    };

    assert!(
        repo.record_first_runtime(computer.id, &installed)
            .await
            .unwrap()
    );
    // An unrelated write keeps it.
    previous_release_write("UPDATE hosted_runtime SET name = name WHERE id = $1").await;
    assert_eq!(
        repo.running_runtime(computer.id).await.unwrap(),
        Some(installed.clone())
    );

    // The previous release's applied update records only its release.
    previous_release_write("UPDATE hosted_runtime SET runtime_version = '4.0.32' WHERE id = $1")
        .await;
    assert_eq!(repo.running_runtime(computer.id).await.unwrap(), None);

    // Its image change, likewise.
    sqlx::query!(
        "UPDATE hosted_runtime SET runtime_bundle = 'c', runtime_digest = 'd' WHERE id = $1",
        computer.id.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();
    previous_release_write(
        "UPDATE hosted_runtime SET image = 'macro-box-agent/2026-12-06b' WHERE id = $1",
    )
    .await;
    assert_eq!(repo.running_runtime(computer.id).await.unwrap(), None);
}

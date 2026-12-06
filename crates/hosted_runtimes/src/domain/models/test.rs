use super::*;

#[test]
fn computer_names_trim_and_validate_character_count() {
    assert_eq!(
        ComputerName::try_new("  build box  ").unwrap().as_str(),
        "build box"
    );
    assert!(ComputerName::try_new("a").is_ok());
    assert!(
        ComputerName::try_new("a234567890123456789012345678901234567890123456789012345678901234")
            .is_ok()
    );
    assert!(
        ComputerName::try_new("é234567890123456789012345678901234567890123456789012345678901234")
            .is_ok()
    );
    for value in [
        "",
        "   ",
        "a2345678901234567890123456789012345678901234567890123456789012345",
    ] {
        assert!(ComputerName::try_new(value).is_err());
        assert!(serde_json::from_value::<ComputerName>(serde_json::json!(value)).is_err());
    }
}

#[test]
fn a_purchase_passes_over_a_roomier_host_whose_pool_is_above_its_ceiling() {
    use crate::domain::overcommit::{
        Percent, PlacementRefusal, PoolLimits, PoolReading, StoragePool,
    };

    let now = DateTime::parse_from_rfc3339("2026-12-06T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let limits = PoolLimits::new(Percent::new(85), chrono::Duration::seconds(30)).unwrap();
    let full = HostId::new(Uuid::from_u128(1));
    let roomy = HostId::new(Uuid::from_u128(2));
    let hosts = vec![
        HostAllocation {
            host: Host {
                id: full,
                name: HostName::try_new("full").unwrap(),
                awake_capacity_units: 10,
                sold_capacity_units: 20,
            },
            sold_units: 0,
            vcpus: 0,
            memory_gib: 0,
            disk_gib: 0,
            pool: StoragePool::Measured(PoolReading {
                used_bytes: 900,
                total_bytes: 1000,
                measured_at: now,
            }),
            pool_limits: limits,
        },
        HostAllocation {
            host: Host {
                id: roomy,
                name: HostName::try_new("roomy").unwrap(),
                awake_capacity_units: 10,
                sold_capacity_units: 20,
            },
            sold_units: 10,
            vcpus: 40,
            memory_gib: 80,
            disk_gib: 1000,
            pool: StoragePool::NotMeasured,
            pool_limits: limits,
        },
    ];

    assert_eq!(
        place(&hosts, 1, now),
        Placement {
            host: Some(roomy),
            passed_over: vec![(full, PlacementRefusal::PoolCeiling)],
        }
    );
    assert_eq!(
        place(&hosts[..1], 1, now),
        Placement {
            host: None,
            passed_over: vec![(full, PlacementRefusal::PoolCeiling)],
        }
    );
}

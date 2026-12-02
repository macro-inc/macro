use super::*;
use macro_user_id::user_id::MacroUserIdStr;

#[tokio::test]
async fn catalog_changes_only_apply_to_new_purchases() {
    use crate::domain::size::{
        CatalogEntry, CatalogEntryId, ComputerResources, DiskGib, MemoryGib, Vcpus,
    };
    let service = ComputerService::new(
        FakeRepo {
            sold_units: 20,
            ..FakeRepo::default()
        },
        FakePlan::default(),
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    );
    let first = service
        .purchase(PurchaseRequest {
            purchase_key: key("buy-dialog-1"),
            team_id: TEAM,
            created_by: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
            size: ComputerSize::Standard,
            name: None,
        })
        .await
        .unwrap()
        .computer_id();
    let service = service.with_catalog(vec![CatalogEntry {
        id: CatalogEntryId::try_new("standard@2026-12".to_owned()).unwrap(),
        size: ComputerSize::Standard,
        resources: ComputerResources {
            vcpus: Vcpus::new(6),
            memory_gib: MemoryGib::new(12),
            disk_gib: DiskGib::new(150),
        },
    }]);
    let second = service
        .purchase(PurchaseRequest {
            purchase_key: key("buy-dialog-2"),
            team_id: TEAM,
            created_by: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
            size: ComputerSize::Standard,
            name: None,
        })
        .await
        .unwrap()
        .computer_id();
    let old = service
        .repo
        .get(first)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(old.catalog_entry.as_str(), "standard@2026-11");
    assert_eq!(
        old.resources,
        ComputerResources {
            vcpus: Vcpus::new(4),
            memory_gib: MemoryGib::new(8),
            disk_gib: DiskGib::new(100)
        }
    );
    assert_eq!(old.resources.units(), 1);
    let new = service
        .repo
        .get(second)
        .await
        .unwrap()
        .unwrap()
        .into_healthy()
        .unwrap();
    assert_eq!(new.catalog_entry.as_str(), "standard@2026-12");
    assert_eq!(
        new.resources,
        ComputerResources {
            vcpus: Vcpus::new(6),
            memory_gib: MemoryGib::new(12),
            disk_gib: DiskGib::new(150)
        }
    );
    assert_eq!(new.resources.units(), 2);
}

#[test]
fn catalog_accessors_return_the_composed_catalog() {
    use crate::domain::size::{
        CatalogEntry, CatalogEntryId, ComputerResources, DiskGib, MemoryGib, Vcpus,
    };
    let entry = CatalogEntry {
        id: CatalogEntryId::try_new("standard@custom".to_owned()).unwrap(),
        size: ComputerSize::Standard,
        resources: ComputerResources {
            vcpus: Vcpus::new(6),
            memory_gib: MemoryGib::new(12),
            disk_gib: DiskGib::new(150),
        },
    };
    let service = ComputerService::new(
        FakeRepo::default(),
        FakePlan::default(),
        FixedClock,
        StaticFleetAttachment(FleetAttachment::Attached),
    )
    .with_catalog(vec![entry.clone()]);

    assert_eq!(service.catalog(), std::slice::from_ref(&entry));
    assert_eq!(service.size_spec(ComputerSize::Standard).unwrap(), &entry);
    assert!(matches!(
        service.size_spec(ComputerSize::Large),
        Err(ComputerError::SizeNotOffered)
    ));
    assert!(service.plan.checks.lock().unwrap().is_empty());
}

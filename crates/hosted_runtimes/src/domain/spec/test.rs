use super::*;

#[test]
fn capacity_uses_recorded_memory_and_cpu_rounding_up() {
    assert_eq!(
        ComputerResources {
            vcpus: Vcpus::new(4),
            memory_gib: MemoryGib::new(8),
            disk_gib: DiskGib::new(100)
        }
        .units(),
        1
    );
    assert_eq!(
        ComputerResources {
            vcpus: Vcpus::new(4),
            memory_gib: MemoryGib::new(9),
            disk_gib: DiskGib::new(100)
        }
        .units(),
        2
    );
    assert_eq!(
        ComputerResources {
            vcpus: Vcpus::new(9),
            memory_gib: MemoryGib::new(8),
            disk_gib: DiskGib::new(100)
        }
        .units(),
        3
    );
}

#[test]
fn every_purchase_buys_todays_standard_computer() {
    let entry = COMPUTER_SPEC.catalog_entry();
    assert_eq!(entry.id.as_str(), "standard@2026-11");
    assert_eq!(
        entry.resources,
        ComputerResources {
            vcpus: Vcpus::new(4),
            memory_gib: MemoryGib::new(8),
            disk_gib: DiskGib::new(100),
        }
    );
}

#[test]
fn the_written_disks_and_units_match_what_the_fleet_derives() {
    let resources = COMPUTER_SPEC.resources();
    assert_eq!(COMPUTER_SPEC.units, resources.units());
    assert_eq!(
        COMPUTER_SPEC.root_disk_gib.get(),
        crate::domain::image::ROOT_DISK_GIB
    );
    assert_eq!(
        crate::domain::image::data_disk_gib(resources),
        Some(COMPUTER_SPEC.home_disk_gib.get())
    );
}

#[test]
fn catalog_entry_ids_are_label_at_version() {
    for valid in ["standard@2026-11", "large-2@2026.11-a", "a@1"] {
        assert!(CatalogEntryId::try_new(valid.to_owned()).is_ok(), "{valid}");
        assert_eq!(CatalogEntryId::from_static(valid).as_str(), valid);
    }
    for invalid in [
        "",
        "standard",
        "@2026-11",
        "standard@",
        "std@2026@11",
        "st d@1",
        "std@1/2",
        "std.x@1",
    ] {
        assert!(
            CatalogEntryId::try_new(invalid.to_owned()).is_err(),
            "{invalid}"
        );
    }
}

#[test]
#[should_panic(expected = "catalog entry must be a label@version identity")]
fn a_malformed_literal_identity_is_refused() {
    let _ = CatalogEntryId::from_static(std::hint::black_box("standard"));
}

use connect_registry::{Access, Status, all_apps};

use super::{CatalogFilter, LISTED_BY_DEFAULT, select};

#[test]
fn the_catalog_lists_live_apps_by_default_and_never_superseded_ones() {
    let apps = all_apps().unwrap();
    let default = CatalogFilter {
        status: Some(LISTED_BY_DEFAULT),
        ..CatalogFilter::default()
    };
    let listed: Vec<_> = select(apps, &default).collect();
    assert!(!listed.is_empty());
    assert!(listed.iter().all(|app| app.status == Status::Live));

    let any = CatalogFilter::default();
    let all: Vec<_> = select(apps, &any).collect();
    assert_eq!(
        all.len(),
        apps.iter()
            .filter(|app| app.superseded_by.is_none())
            .count()
    );
    assert!(all.iter().all(|app| app.superseded_by.is_none()));
    assert!(all.len() >= listed.len());

    let api = CatalogFilter {
        access: Some(Access::Api),
        ..CatalogFilter::default()
    };
    assert!(select(apps, &api).all(|app| app.access.contains(&Access::Api)));
}

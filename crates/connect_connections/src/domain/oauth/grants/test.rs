use connect_registry::{Access, all_apps};

use super::connection_access_for;
use crate::domain::ApiLeg;

#[test]
fn an_app_gone_from_the_catalog_serves_nothing() {
    let apps = all_apps().unwrap();
    let leg = ApiLeg::default();
    assert!(connection_access_for(apps, "no-such-app", &[], &leg).is_empty());
    let app = apps.first().unwrap();
    let access = connection_access_for(apps, app.id.as_str(), &[], &leg);
    assert_eq!(access.first(), Some(&Access::Mcp));
}

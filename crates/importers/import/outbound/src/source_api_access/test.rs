use super::*;
use connectors_outbound::fake::{FakeConnection, FakeConnectors};

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|import@example.com").unwrap()
}

/// Only a source whose app the catalog lists with API access is
/// reachable; one listed for MCP only stays unavailable even once the user
/// connects it.
#[tokio::test]
async fn only_apps_listed_with_an_api_are_reachable() {
    let access = ConnectorsApiAccess(Arc::new(
        FakeConnectors::new()
            .with_service_app("linear", true)
            .with_service_app("attio", false)
            .with_service_app("hubspot", false)
            .with_connection(&user(), FakeConnection::app("attio"))
            .build(),
    ));

    for (source, reachable) in [
        (ImportSource::Linear, true),
        (ImportSource::Attio, false),
        (ImportSource::Hubspot, false),
        (ImportSource::Asana, false),
        (ImportSource::Clickup, false),
    ] {
        assert_eq!(
            access.reachable(&user(), source).await.unwrap(),
            reachable,
            "{source:?}"
        );
    }
}

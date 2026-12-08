use std::sync::Arc;
use std::time::Duration;

use macro_user_id::user_id::MacroUserIdStr;
use {connectors_outbound::fake::FakeConnection, connectors_outbound::fake::FakeConnectors};

use super::*;
use crate::client::AttioApi;
use import_attio_core::AttioConnections;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").unwrap()
}

async fn read(standin: AttioStandin) -> import_attio_core::Inventory {
    let fake = FakeConnectors::new()
        .with_catalog_app("attio")
        .with_connection(
            &user(),
            FakeConnection::app("attio")
                .naming_its_account()
                .answering_with(move |call| {
                    standin.respond(&call.method, &call.url, call.body.as_ref())
                }),
        );
    AttioApi::new(Arc::new(fake.build()))
        .inventory(&user(), &|_| {})
        .await
        .unwrap()
}

#[tokio::test(start_paused = true)]
async fn the_client_reads_the_whole_stand_in_workspace() {
    let started = tokio::time::Instant::now();
    let inventory = read(AttioStandin::new()).await;

    assert_eq!(inventory.workspace.slug, "standin-synthetic");
    assert_eq!(inventory.companies.len(), 5);
    assert_eq!(inventory.people.len(), 3);
    assert_eq!(inventory.deals.len(), 3);
    assert_eq!(inventory.members.len(), 2);
    assert_eq!(inventory.stages.len(), 5);
    assert!(inventory.warnings.is_empty(), "{:?}", inventory.warnings);
    // Paced, never bursting.
    assert!(started.elapsed() >= Duration::from_millis(900));
}

#[tokio::test(start_paused = true)]
async fn without_deals_the_stand_in_lists_no_deals() {
    let inventory = read(AttioStandin::new().without_deals()).await;

    assert!(inventory.deals.is_empty());
    assert_eq!(inventory.companies.len(), 5);
    assert!(LABEL.contains("not Attio"));
}

//! Removing every connection of an account, as closing it does.

use super::*;

/// [`user`] as an agent teammate's account would be: the rows are held by
/// [`user`], so the agent's are listed under its own id below.
fn agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|teammate@agents.macro.invalid").unwrap()
}

fn account() -> ClosingAccount {
    ClosingAccount::agent(agent()).unwrap()
}

fn agent_row(source: SourceKind, key: ConnectorKey) -> FakeRow {
    let api = source == SourceKind::ConnectorService;
    FakeRow::new(agent(), source, key, api)
}

#[tokio::test]
async fn removing_everything_removes_each_connection_in_every_source_and_no_one_elses() {
    let world = World::new()
        .holding(agent_row(SourceKind::ConnectorService, app_key("notion")))
        .holding(agent_row(SourceKind::ConnectorService, app_key("linear")))
        .holding(agent_row(SourceKind::GithubLink, app_key("github")))
        .holding(agent_row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .holding(row(SourceKind::ConnectorService, app_key("notion")));
    let connectors = world.connectors();

    let closed = connectors.remove_all(&account()).await;

    assert_eq!(closed.removed.len(), 4);
    assert!(closed.failure.is_none());
    assert!(connectors.list(&agent()).await.unwrap().is_empty());
    let rows = world.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].user, user());
}

#[tokio::test]
async fn removing_everything_from_someone_holding_nothing_removes_nothing() {
    let closed = World::new().connectors().remove_all(&account()).await;

    assert!(closed.removed.is_empty());
    assert!(closed.failure.is_none());
}

#[tokio::test]
async fn a_failed_removal_fails_the_call_and_reports_the_rest_as_removed() {
    let world = World::new()
        .holding(agent_row(SourceKind::ConnectorService, app_key("notion")))
        .holding(agent_row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .removal_down(SourceKind::ConnectorService);

    let closed = world.connectors().remove_all(&account()).await;

    assert!(matches!(closed.failure, Some(ConnectorsError::Internal(_))));
    assert_eq!(closed.removed, [server_key(STRIPE_SERVER)]);
    let rows = world.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].source, SourceKind::ConnectorService);
}

#[tokio::test]
async fn a_source_that_cannot_list_fails_the_call_after_the_others_are_removed() {
    let world = World::new()
        .holding(agent_row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .holding(agent_row(SourceKind::ConnectorService, app_key("notion")))
        .source_down(SourceKind::ConnectorService);

    let closed = world.connectors().remove_all(&account()).await;

    assert!(closed.failure.is_some());
    assert_eq!(closed.removed, [server_key(STRIPE_SERVER)]);

    let rows = world.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].source, SourceKind::ConnectorService);
}

#[tokio::test]
async fn a_deleted_persons_account_is_closed_at_once() {
    let world = World::new()
        .holding(row(SourceKind::ConnectorService, app_key("notion")))
        .holding(row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .holding(agent_row(SourceKind::ConnectorService, app_key("linear")));

    let closed = world
        .connectors()
        .remove_all(&ClosingAccount::deleted(user()))
        .await;

    assert_eq!(closed.removed.len(), 2);
    assert!(closed.failure.is_none());
    let rows = world.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].user, agent());
}

#[test]
fn only_an_agent_teammates_account_is_closed_as_an_agent() {
    assert!(ClosingAccount::agent(user()).is_none());
    assert!(
        ClosingAccount::agent(
            MacroUserIdStr::parse_from_str("macro|teammate@Agents.Macro.Invalid").unwrap()
        )
        .is_some()
    );
}

//! Removing every connection of an account, as closing it does.

use super::*;

#[tokio::test]
async fn removing_everything_removes_each_connection_in_every_source_and_no_one_elses() {
    let world = World::new()
        .holding(row(SourceKind::Pipedream, app_key("notion")))
        .holding(row(SourceKind::Connect, app_key("linear")))
        .holding(row(SourceKind::GithubLink, app_key("github")))
        .holding(row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .holding(FakeRow::new(
            other_user(),
            SourceKind::Pipedream,
            app_key("notion"),
            true,
        ));
    let connectors = world.connectors();

    assert_eq!(connectors.remove_all(&user()).await.unwrap().len(), 4);

    assert!(connectors.list(&user()).await.unwrap().is_empty());
    let rows = world.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].user, other_user());
}

#[tokio::test]
async fn removing_everything_from_someone_holding_nothing_removes_nothing() {
    assert!(
        World::new()
            .connectors()
            .remove_all(&user())
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_failed_removal_fails_the_call_after_removing_the_rest() {
    let world = World::new()
        .holding(row(SourceKind::Pipedream, app_key("notion")))
        .holding(row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .removal_down(SourceKind::Pipedream);

    let error = world.connectors().remove_all(&user()).await.unwrap_err();

    assert!(matches!(error, ConnectorsError::Internal(_)));
    let rows = world.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].source, SourceKind::Pipedream);
}

#[tokio::test]
async fn a_source_that_cannot_list_fails_the_call_after_the_others_are_removed() {
    let world = World::new()
        .holding(row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .holding(row(SourceKind::Pipedream, app_key("notion")))
        .source_down(SourceKind::Pipedream);

    assert!(world.connectors().remove_all(&user()).await.is_err());

    let rows = world.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].source, SourceKind::Pipedream);
}

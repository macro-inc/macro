//! Public links: the visitor's view, reports and the team's review.

use models_permissions::share_permission::access_level::AccessLevel;

use super::*;
use crate::domain::models::Audience;

const TEAM: uuid::Uuid = uuid::Uuid::from_u128(0x0190f5a0_0000_7000_8000_0000000000f1);
const OTHER_TEAM: uuid::Uuid = uuid::Uuid::from_u128(0x0190f5a0_0000_7000_8000_0000000000f2);

fn link(service: &Service, link_is_public: bool, team_allows: bool) {
    service.records.public_links.lock().unwrap().insert(
        DOCUMENT.to_owned(),
        PublicLinkFacts {
            link_is_public,
            team_allows,
        },
    );
}

fn owner() -> EntityAccessReceipt<OwnerAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        ava(),
        DOCUMENT,
        EntityType::Document,
    )
}

fn admin_of(team: uuid::Uuid) -> EntityAccessReceipt<AdminTeamRole> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        ava(),
        &team.to_string(),
        EntityType::Team,
    )
}

#[tokio::test]
async fn a_visitor_gets_the_current_version_only_while_the_link_serves() {
    let service = service_with(true);
    created(&service).await;
    service
        .publish(&edit(), 1, page(&[("index.html", "<p>two</p>")]), now())
        .await
        .unwrap();

    for (link_is_public, team_allows) in [(false, true), (true, false)] {
        link(&service, link_is_public, team_allows);
        assert!(matches!(
            service.visitor_view(DOCUMENT, None, now()).await,
            Err(ArtifactError::NotFound)
        ));
    }

    link(&service, true, true);
    let visitor = service.visitor_view(DOCUMENT, None, now()).await.unwrap();
    assert_eq!(visitor.name, "Pipeline");
    assert_eq!(visitor.view.version, 2);
    let grant = service
        .tokens
        .verify(&visitor.view.token, DOCUMENT, now())
        .unwrap();
    assert_eq!(grant.version, 2);
    assert_eq!(grant.viewer, "visitor");

    service
        .documents
        .trashed
        .lock()
        .unwrap()
        .push(DOCUMENT.to_owned());
    assert!(matches!(
        service.visitor_view(DOCUMENT, None, now()).await,
        Err(ArtifactError::NotFound)
    ));
}

fn viewer_at(user: &str, level: AccessLevel) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::try_new_authenticated_user(
        MacroUserIdStr::try_from(format!("macro|{user}@example.com")).unwrap(),
        entity_access::domain::models::Entity {
            entity_id: DOCUMENT.to_owned(),
            entity_type: EntityType::Document,
        },
        entity_access::domain::models::EntityPermission::AccessLevel {
            access_level: level,
        },
    )
    .unwrap()
}

#[tokio::test]
async fn on_a_public_link_only_the_organization_and_grant_holders_get_their_own_view() {
    let service = service_with(true);
    created(&service).await;
    link(&service, true, true);
    service
        .records
        .members
        .lock()
        .unwrap()
        .push("macro|cara@example.com".to_owned());
    service
        .documents
        .granted
        .lock()
        .unwrap()
        .push("macro|dan@example.com".to_owned());

    // A member of the owner's organization, signed in, gets their own view.
    let member = viewer_at("cara", AccessLevel::View);
    assert_eq!(service.audience(&member).await.unwrap(), Audience::Viewer);
    service.view(&member, None, None, now()).await.unwrap();

    // Someone with a grant of their own, and anyone above View (a link never
    // grants more), keeps their own view too.
    for viewer in [
        viewer_at("dan", AccessLevel::View),
        viewer_at("eve", AccessLevel::Comment),
    ] {
        assert_eq!(service.audience(&viewer).await.unwrap(), Audience::Viewer);
    }

    // A signed-in outsider here only by the link gets the visitor's view.
    let outsider = viewer_at("finn", AccessLevel::View);
    assert_eq!(
        service.audience(&outsider).await.unwrap(),
        Audience::Visitor
    );
    assert!(matches!(
        service.view(&outsider, None, None, now()).await,
        Err(ArtifactError::LinkOnly)
    ));

    // Signed out is always a visitor.
    let signed_out = EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_internal_user(
        DOCUMENT,
        EntityType::Document,
    );
    assert_eq!(
        service.audience(&signed_out).await.unwrap(),
        Audience::Visitor
    );

    // Without a public link, whoever can open it is a viewer.
    link(&service, false, true);
    assert_eq!(service.audience(&outsider).await.unwrap(), Audience::Viewer);
}

/// Someone here only by the public link reads no version, file or record
/// through the signed-in routes, even after the team turns public links
/// off: old versions can hold what the owner removed, and only the public
/// page checks that the link still serves.
#[tokio::test]
async fn a_link_only_caller_reads_no_version_or_file() {
    let service = service_with(true);
    created(&service).await;
    let outsider = viewer_at("finn", AccessLevel::View);
    for team_allows in [true, false] {
        link(&service, true, team_allows);
        assert!(matches!(
            service.artifact(&outsider).await,
            Err(ArtifactError::LinkOnly)
        ));
        assert!(matches!(
            service.versions(&outsider).await,
            Err(ArtifactError::LinkOnly)
        ));
        assert!(matches!(
            service.version(&outsider, 1).await,
            Err(ArtifactError::LinkOnly)
        ));
        assert!(matches!(
            service.files(&outsider, 1).await,
            Err(ArtifactError::LinkOnly)
        ));
    }

    // The owner, with a grant of their own, still reads them.
    service.versions(&view()).await.unwrap();
    service.files(&view(), 1).await.unwrap();
}

#[tokio::test]
async fn the_owner_sees_the_visitors_view_before_the_link_is_on() {
    let service = service_with(true);
    created(&service).await;

    let preview = service
        .preview_visitor_view(&owner(), None, now())
        .await
        .unwrap();
    assert_eq!(preview.view.version, 1);
    let grant = service
        .tokens
        .verify(&preview.view.token, DOCUMENT, now())
        .unwrap();
    assert_eq!(grant.viewer, "visitor");
}

#[tokio::test]
async fn a_report_needs_a_page_that_serves_and_says_what_is_wrong() {
    let service = service_with(true);
    created(&service).await;

    assert!(matches!(
        service
            .report(DOCUMENT, "It asks for a password".to_owned())
            .await,
        Err(ArtifactError::NotFound)
    ));

    link(&service, true, true);
    assert!(matches!(
        service.report(DOCUMENT, "   ".to_owned()).await,
        Err(ArtifactError::InvalidRequest(_))
    ));
    service
        .report(DOCUMENT, " It asks for a password ".to_owned())
        .await
        .unwrap();
    let reports = service.records.reports.lock().unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].0.reason, "It asks for a password");
    assert_eq!(reports[0].0.version, 1);
}

#[tokio::test]
async fn a_team_admin_takes_down_only_pages_owned_in_their_team() {
    let service = service_with(true);
    created(&service).await;
    link(&service, true, true);
    service
        .records
        .owner_teams
        .lock()
        .unwrap()
        .insert(DOCUMENT.to_owned(), TEAM);
    service
        .report(DOCUMENT, "It asks for a password".to_owned())
        .await
        .unwrap();

    assert!(
        service
            .open_reports(&admin_of(OTHER_TEAM))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        service
            .review_reports(&admin_of(OTHER_TEAM), DOCUMENT, ReportDecision::TakeDown)
            .await,
        Err(ArtifactError::NotFound)
    ));
    assert!(
        service
            .documents
            .links_turned_off
            .lock()
            .unwrap()
            .is_empty()
    );

    assert_eq!(
        service.open_reports(&admin_of(TEAM)).await.unwrap().len(),
        1
    );
    service
        .review_reports(&admin_of(TEAM), DOCUMENT, ReportDecision::TakeDown)
        .await
        .unwrap();
    assert_eq!(
        *service.documents.links_turned_off.lock().unwrap(),
        vec![DOCUMENT.to_owned()]
    );
    assert!(
        service
            .open_reports(&admin_of(TEAM))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_team_keeps_public_links_off_until_an_admin_turns_them_on() {
    let service = service_with(true);
    let member = EntityAccessReceipt::<MemberTeamRole>::dangerously_assert_authenticated_user(
        ava(),
        &TEAM.to_string(),
        EntityType::Team,
    );
    assert!(
        !service
            .team_settings(&member)
            .await
            .unwrap()
            .public_links_enabled
    );

    service
        .update_team_settings(
            &admin_of(TEAM),
            TeamArtifactSettings {
                public_links_enabled: true,
            },
        )
        .await
        .unwrap();
    assert!(
        service
            .team_settings(&member)
            .await
            .unwrap()
            .public_links_enabled
    );
}

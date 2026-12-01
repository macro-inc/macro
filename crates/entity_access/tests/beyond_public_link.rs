//! Access beyond link shares, over the documents fixture: a private link
//! opens only through grants (owner, share, team, channel, project), never
//! through a public or team link share, and those link shares themselves keep
//! working exactly as before.

use entity_access::{
    domain::{
        models::{AccessLevel, EntityType},
        ports::{AccessBeyondPublicLink, EntityAccessService},
        service::EntityAccessServiceImpl,
    },
    outbound::PgAccessRepository,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;

const VIEWER: &str = "macro|viewer@batch.test";
const OUTSIDER: &str = "macro|outsider@batch.test";

const EDIT_GRANT_AND_PUBLIC_VIEW: &str = "d0000000-0000-0000-0000-000000000003";
const PUBLIC_COMMENT_ONLY: &str = "d0000000-0000-0000-0000-000000000004";
const TEAMMATE_TEAM_LINK: &str = "d0000000-0000-0000-0000-000000000005";
const OTHER_TEAM_LINK: &str = "d0000000-0000-0000-0000-000000000006";
const ATTACHMENT_ON_PUBLIC_PARENT: &str = "d0000000-0000-0000-0000-000000000017";
const VIEW_GRANT: &str = "d0000000-0000-0000-0000-000000000002";
const NOTHING: &str = "d0000000-0000-0000-0000-000000000025";
const PUBLIC_AND_GRANTED: &str = "d0000000-0000-0000-0000-000000000030";
const PUBLIC_AND_TEAM_GRANTED: &str = "d0000000-0000-0000-0000-000000000031";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_owned()).expect("valid user id")
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../fixtures",
        scripts("documents_access", "beyond_public_link")
    )
)]
async fn only_macro_permissions_count_beyond_a_public_link(pool: PgPool) {
    let service = EntityAccessServiceImpl::new(PgAccessRepository::new(pool));
    let cases = [
        (VIEWER, EDIT_GRANT_AND_PUBLIC_VIEW, true),
        (VIEWER, VIEW_GRANT, true),
        (VIEWER, TEAMMATE_TEAM_LINK, false),
        (VIEWER, ATTACHMENT_ON_PUBLIC_PARENT, false),
        (VIEWER, PUBLIC_AND_GRANTED, true),
        (VIEWER, PUBLIC_AND_TEAM_GRANTED, true),
        (VIEWER, PUBLIC_COMMENT_ONLY, false),
        (VIEWER, OTHER_TEAM_LINK, false),
        (VIEWER, NOTHING, false),
        (OUTSIDER, PUBLIC_COMMENT_ONLY, false),
        (OUTSIDER, PUBLIC_AND_GRANTED, false),
        (OUTSIDER, VIEW_GRANT, false),
    ];

    for (person, document, expected) in cases {
        let beyond = service
            .has_access_beyond_public_link(&user(person).0, document, EntityType::Document)
            .await
            .expect("access check");
        assert_eq!(beyond, expected, "{person} on {document}");
    }
}

/// Link shares are untouched: anyone (or, for a team link, any teammate)
/// still gets what the link grants through the ordinary access check.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../fixtures",
        scripts("documents_access", "beyond_public_link")
    )
)]
async fn public_links_still_open_for_anyone(pool: PgPool) {
    let service = EntityAccessServiceImpl::new(PgAccessRepository::new(pool));
    let outsider = user(OUTSIDER);
    let viewer = user(VIEWER);
    let cases = [
        (None, PUBLIC_COMMENT_ONLY, Some(AccessLevel::Comment)),
        (
            Some(&outsider.0),
            PUBLIC_COMMENT_ONLY,
            Some(AccessLevel::Comment),
        ),
        (None, EDIT_GRANT_AND_PUBLIC_VIEW, Some(AccessLevel::View)),
        (
            Some(&outsider.0),
            EDIT_GRANT_AND_PUBLIC_VIEW,
            Some(AccessLevel::View),
        ),
        (
            Some(&outsider.0),
            PUBLIC_AND_GRANTED,
            Some(AccessLevel::View),
        ),
        (Some(&viewer.0), TEAMMATE_TEAM_LINK, Some(AccessLevel::Edit)),
        (None, VIEW_GRANT, None),
    ];

    for (person, document, expected) in cases {
        let level = service
            .get_access_level(person, document, EntityType::Document)
            .await
            .expect("access check");
        assert_eq!(level, expected, "{person:?} on {document}");
    }
}

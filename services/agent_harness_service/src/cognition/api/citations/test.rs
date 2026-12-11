use super::*;
use crate::cognition::api::context::test_api_context;
use axum::body::Body;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use tower::ServiceExt;
use {
    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
    macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER,
};

const PRIVATE: &str = "f0000000-0000-0000-0000-00000000c001";
const PUBLIC: &str = "f0000000-0000-0000-0000-00000000c002";
const DELETED: &str = "f0000000-0000-0000-0000-00000000c003";
const DELETED_PUBLIC: &str = "f0000000-0000-0000-0000-00000000c004";
const MISSING: &str = "f0000000-0000-0000-0000-00000000c0ff";

const OWNER: &str = "macro|owner@citation.test";
const VIEWER: &str = "macro|viewer@citation.test";
const STRANGER: &str = "macro|stranger@citation.test";

/// Who asks for a citation.
#[derive(Clone, Copy, Debug)]
enum Caller {
    Anonymous,
    User(&'static str),
    /// An internal service acting for no one.
    Service,
    /// A credential that does not authenticate.
    BadToken,
}

async fn get_citation(pool: sqlx::PgPool, caller: Caller, id: &str) -> (StatusCode, String) {
    let ctx = test_api_context(pool).await;
    let app = Router::new()
        .nest("/citations", router())
        .with_state((*ctx).clone());
    let mut request = axum::http::Request::builder()
        .method("GET")
        .uri(format!("/citations/{id}"));
    match caller {
        Caller::Anonymous => {}
        Caller::User(user) => {
            request = request
                .header(INTERNAL_API_KEY_HEADER, "testing")
                .header(INTERNAL_MACRO_USER_ID_HEADER, user);
        }
        Caller::Service => {
            request = request.header(INTERNAL_API_KEY_HEADER, "testing");
        }
        Caller::BadToken => {
            request = request.header(axum::http::header::AUTHORIZATION, "Bearer not-a-token");
        }
    }
    let response = app
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("citations"))
)]
async fn a_citation_is_read_only_by_whoever_may_view_its_document(pool: sqlx::PgPool) {
    let mut wrong = Vec::new();
    for (caller, id, expected) in [
        (Caller::User(OWNER), PRIVATE, StatusCode::OK),
        (Caller::User(VIEWER), PRIVATE, StatusCode::OK),
        (Caller::User(STRANGER), PRIVATE, StatusCode::NOT_FOUND),
        (Caller::Anonymous, PRIVATE, StatusCode::NOT_FOUND),
        // Anyone may open a document shared with anyone who has the link.
        (Caller::User(STRANGER), PUBLIC, StatusCode::OK),
        (Caller::Anonymous, PUBLIC, StatusCode::OK),
        // A deleted document is its owner's alone.
        (Caller::User(OWNER), DELETED, StatusCode::OK),
        (Caller::User(VIEWER), DELETED, StatusCode::NOT_FOUND),
        (Caller::User(OWNER), DELETED_PUBLIC, StatusCode::OK),
        (Caller::Anonymous, DELETED_PUBLIC, StatusCode::NOT_FOUND),
        (Caller::Service, PRIVATE, StatusCode::OK),
        (Caller::User(OWNER), MISSING, StatusCode::NOT_FOUND),
    ] {
        let (status, _) = get_citation(pool.clone(), caller, id).await;
        if status != expected {
            wrong.push(format!(
                "{caller:?} reading {id}: {status}, want {expected}"
            ));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("citations"))
)]
async fn a_refused_citation_reads_like_one_that_does_not_exist(pool: sqlx::PgPool) {
    for caller in [Caller::User(STRANGER), Caller::Anonymous] {
        let refused = get_citation(pool.clone(), caller, PRIVATE).await;
        let missing = get_citation(pool.clone(), caller, MISSING).await;
        assert_eq!(refused, missing, "{caller:?}");
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("citations"))
)]
async fn a_bad_credential_is_refused_whether_or_not_the_citation_exists(pool: sqlx::PgPool) {
    let real = get_citation(pool.clone(), Caller::BadToken, PUBLIC).await;
    let missing = get_citation(pool, Caller::BadToken, MISSING).await;
    assert_eq!(real.0, StatusCode::UNAUTHORIZED);
    assert_eq!(real, missing);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("citations"))
)]
async fn a_granted_citation_points_into_its_document(pool: sqlx::PgPool) {
    let (status, body) = get_citation(pool, Caller::User(VIEWER), PRIVATE).await;
    assert_eq!(status, StatusCode::OK);
    let part: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(part["id"], PRIVATE);
    assert_eq!(part["document_id"], "d0000000-0000-0000-0000-00000000c001");
    assert_eq!(part["reference"]["kind"], "pdf");
    assert_eq!(part["reference"]["page_index"], 1);
}

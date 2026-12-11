//! A merged company's old id, over the CRM's HTTP routes with the real access
//! checks and storage, for each role on the team and a caller outside it.

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::company_test_fixtures::insert_company_alias;

use super::previews::{MEMBER, OUTSIDER, OWNER, app, send};

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS", fixtures("fixtures/previews.sql"))]
async fn merged_panel_history(pool: PgPool) {
    use activity_core::{
        Activity, Actor, EntityType,
        models::CommonAction,
        ports::{ActivityReads, ActivityRepo},
        property_visibility::{ActivityPropertyVisibility, PropertyVisibilityFuture},
        visible_reads::VisibleActivityReads,
    };
    use activity_outbound::{
        entity_access_audience::EntityAccessActivityAudience, pg_activity_repo::PgActivityRepo,
    };
    use entity_access_core::{
        models::ViewAccessLevel, ports::EntityAccessService, service::EntityAccessServiceImpl,
    };
    use entity_access_outbound::PgAccessRepository;
    use macro_user_id::user_id::MacroUserIdStr;
    use std::sync::Arc;

    struct Definitions;
    impl ActivityPropertyVisibility for Definitions {
        fn visible_properties<'a>(
            &'a self,
            _: Option<&'a model_owner::Owner>,
            _: &'a [Uuid],
        ) -> PropertyVisibilityFuture<'a> {
            Box::pin(async { Ok([Uuid::from_u128(0x102)].into()) })
        }
    }

    let access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        pool.clone(),
    )));
    let repo = PgActivityRepo::new(pool.clone());
    let reads = VisibleActivityReads::new(
        repo.clone(),
        EntityAccessActivityAudience::new(access.clone()),
        Arc::new(Definitions),
    );
    let member = MacroUserIdStr::parse_from_str(MEMBER).unwrap();
    let owner = MacroUserIdStr::parse_from_str(OWNER).unwrap();
    let outsider = MacroUserIdStr::parse_from_str(OUTSIDER).unwrap();
    let at = chrono::DateTime::parse_from_rfc3339("2026-11-01T12:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);

    for (kind, kept, archived) in [
        (
            EntityType::CrmCompany,
            Uuid::from_u128(101),
            Uuid::from_u128(106),
        ),
        (
            EntityType::CrmContact,
            Uuid::from_u128(1001),
            Uuid::from_u128(1003),
        ),
    ] {
        let old = Uuid::now_v7();
        let older = Uuid::now_v7();
        let archived_old = Uuid::now_v7();
        for (source, current) in [(old, kept), (older, kept), (archived_old, archived)] {
            if kind == EntityType::CrmCompany {
                insert_company_alias(&pool, source, current).await;
            } else {
                crate::company_test_fixtures::insert_contact_alias(&pool, source, current).await;
            }
        }
        let mut activities = Vec::new();
        for (id, seconds) in [
            (kept, 1),
            (old, 2),
            (older, 2),
            (kept, 3),
            (archived_old, 4),
        ] {
            activities.push(Activity::common(
                Uuid::now_v7(),
                0,
                Actor::new_from_user(owner.clone()),
                None,
                kind,
                id.to_string(),
                CommonAction::PropertyChanged(activity_core::PropertyChange {
                    property: Uuid::from_u128(0x102).to_string(),
                    from: Some(json!("before")),
                    to: Some(json!("after")),
                }),
                at + chrono::Duration::seconds(seconds),
            ));
        }
        repo.insert_activities(&activities).await.unwrap();
        let kept_key = (kind, kept.to_string());
        let archived_key = (kind, archived.to_string());
        let keys = [kept_key.clone(), archived_key.clone(), kept_key.clone()];
        let result = reads.entity_activity(&member, &keys, 3).await.unwrap();
        let panel = &result[&kept_key];
        let mut expected: Vec<_> = activities
            .iter()
            .filter(|row| {
                row.entity_id != archived.to_string() && row.entity_id != archived_old.to_string()
            })
            .collect();
        expected.sort_unstable_by_key(|row| std::cmp::Reverse((row.occurred_at, row.id)));
        expected.truncate(3);
        assert_eq!(
            panel.iter().map(|row| row.id).collect::<Vec<_>>(),
            expected.iter().map(|row| row.id).collect::<Vec<_>>(),
            "one ordered limit across current and retired ids, including tied timestamps"
        );
        assert_eq!(
            panel
                .iter()
                .map(|row| row.entity_id.clone())
                .collect::<Vec<_>>(),
            expected
                .iter()
                .map(|row| row.entity_id.clone())
                .collect::<Vec<_>>(),
            "history keeps original entity ids, as feed links and labels expect"
        );
        assert!(
            panel.iter().all(|row| matches!(
                &row.action,
                activity_core::RecordedAction::Known(activity_core::Action::PropertyChanged(change))
                    if change.from == Some(json!("before")) && change.to == Some(json!("after"))
            )),
            "merged property history retains its recorded values"
        );
        assert!(!result.contains_key(&archived_key));
        assert_eq!(
            reads.entity_activity(&owner, &keys, 20).await.unwrap()[&archived_key].len(),
            1
        );
        assert!(
            reads
                .entity_activity(&outsider, &keys, 20)
                .await
                .unwrap()
                .is_empty()
        );

        sqlx::query!(
            "UPDATE team_user SET crm_access = false WHERE user_id = $1",
            MEMBER
        )
        .execute(&pool)
        .await
        .unwrap();
        assert!(
            reads
                .entity_activity(&member, &keys, 20)
                .await
                .unwrap()
                .is_empty()
        );
        sqlx::query!(
            "UPDATE team_user SET crm_access = true WHERE user_id = $1",
            MEMBER
        )
        .execute(&pool)
        .await
        .unwrap();

        let old_keys = [(kind, old.to_string()), (kind, older.to_string())];
        assert!(
            reads
                .entity_activity(&owner, &old_keys, 20)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            access
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    &owner,
                    None,
                    &old.to_string(),
                    kind
                )
                .await
                .is_err(),
            "an old id grants no access even to an admin"
        );

        let private = Activity::common(
            Uuid::now_v7(),
            0,
            Actor::new_from_user(owner.clone()),
            None,
            kind,
            old.to_string(),
            CommonAction::PropertyChanged(activity_core::PropertyChange {
                property: Uuid::from_u128(0x101).to_string(),
                from: None,
                to: Some(json!("private")),
            }),
            at + chrono::Duration::seconds(5),
        );
        let private_id = private.id;
        repo.insert_activities(&[private]).await.unwrap();
        let result = reads
            .entity_activity(&member, &[kept_key.clone()], 20)
            .await
            .unwrap();
        assert_eq!(result[&kept_key].len(), 4);
        assert!(result[&kept_key].iter().all(|row| row.id != private_id));
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS", fixtures("fixtures/previews.sql"))]
async fn an_old_id_previews_and_reads_the_company_it_was_merged_into(pool: PgPool) {
    let visible = Uuid::from_u128(101);
    let hidden = Uuid::from_u128(106);
    let (into_visible, into_hidden) = (Uuid::now_v7(), Uuid::now_v7());
    insert_company_alias(&pool, into_visible, visible).await;
    insert_company_alias(&pool, into_hidden, hidden).await;
    let app = app(pool);
    let requested = [into_visible, into_hidden, visible];

    for (user, opens_visible, opens_hidden) in [
        (OWNER, true, true),
        (MEMBER, true, false),
        (OUTSIDER, false, false),
    ] {
        let (status, previews) = send(
            &app,
            user,
            "/previews",
            Some(json!({ "companyIds": requested })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{user}");
        let answers = previews["companies"].as_array().unwrap();
        let answer = |id: Uuid| answers.iter().find(|answer| answer["id"] == json!(id));

        for (old_id, company, opens) in [
            (into_visible, visible, opens_visible),
            (into_hidden, hidden, opens_hidden),
        ] {
            let (status, read) = send(&app, user, &format!("/companies/{old_id}"), None).await;
            let Some(preview) = answer(old_id) else {
                assert!(!opens, "{user} {old_id}");
                assert_eq!(status, StatusCode::UNAUTHORIZED, "{user} {old_id}");
                continue;
            };
            assert!(opens, "{user} {old_id}");
            assert_eq!(preview["mergedInto"], json!(company), "{user}");
            assert_eq!(status, StatusCode::OK, "{user} {old_id}");
            assert_eq!(read["id"], json!(company), "{user}");
            assert_eq!(preview["name"], read["name"], "{user}");
            assert_eq!(preview["updatedAt"], read["updatedAt"], "{user}");
        }

        if let Some(preview) = answer(visible) {
            assert!(preview.get("mergedInto").is_none(), "{user}");
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS", fixtures("fixtures/previews.sql"))]
async fn a_contact_moved_to_an_old_id_joins_the_company_it_was_merged_into(pool: PgPool) {
    let (into_visible, into_foreign) = (Uuid::now_v7(), Uuid::now_v7());
    insert_company_alias(&pool, into_visible, Uuid::from_u128(105)).await;
    insert_company_alias(&pool, into_foreign, Uuid::from_u128(201)).await;
    let contact = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, team_id, name, first_interaction, last_interaction)
         VALUES ($1, $2, 'By name', now(), now())",
        contact,
        Uuid::from_u128(0xa),
    )
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool);
    let put = async |company: Uuid| {
        let response = app
            .clone()
            .oneshot(
                Request::put(format!("/contacts/{contact}/company"))
                    .header("authorization", format!("Bearer {MEMBER}"))
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "companyId": company }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        (status, body)
    };

    // Another team's company stays as unavailable through an old id.
    let (status, _) = put(into_foreign).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, moved) = put(into_visible).await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["companyId"], json!(Uuid::from_u128(105)));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/private_previews.sql")
)]
async fn a_private_companys_domain_answers_as_an_archived_company_does(pool: PgPool) {
    let app = app(pool.clone());
    let team = Uuid::from_u128(10);
    let archived = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_companies (id, team_id, custom_name, hidden, first_interaction, last_interaction)
         VALUES ($1, $2, '[dev-verify] Archived company', TRUE, now(), now())",
        archived,
        team,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, 'archived.example.com')",
        archived,
        team,
    )
    .execute(&pool)
    .await
    .unwrap();
    let put_domain = |viewer: &'static str, domain: &'static str| {
        let app = app.clone();
        async move {
            let response = app
                .oneshot(
                    Request::put(format!("/companies/{}/domains", Uuid::from_u128(102)))
                        .header("authorization", format!("Bearer {viewer}"))
                        .header("content-type", "application/json")
                        .body(Body::from(json!({"domain": domain}).to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or_default(),
            )
        }
    };
    let create = |viewer: &'static str, domain: &'static str| {
        send(
            &app,
            viewer,
            "/companies",
            Some(json!({"name": "[dev-verify] Requested company", "domain": domain})),
        )
    };
    // What a member hears about a company they can't see.
    let archived_create = create("macro|teammate@example.com", "archived.example.com").await;
    let archived_add = put_domain("macro|teammate@example.com", "archived.example.com").await;
    assert_eq!(archived_create.0, StatusCode::CONFLICT);
    assert_eq!(archived_add.0, StatusCode::CONFLICT);
    let mut mismatches = Vec::new();
    for viewer in [
        "macro|teammate@example.com",
        "macro|admin@example.com",
        "macro|team-owner@example.com",
    ] {
        for domain in ["private.example.com", "PRIVATE.EXAMPLE.COM"] {
            let created = create(viewer, domain).await;
            if created != archived_create || created.1.to_string().contains("private") {
                mismatches.push(format!("{viewer}: create {domain}: {}", created.1));
            }
            let added = put_domain(viewer, domain).await;
            if added != archived_add || added.1.to_string().contains("private") {
                mismatches.push(format!("{viewer}: add {domain}: {}", added.1));
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "private domain conflicts differ from an archived company's: {mismatches:?}"
    );
    // Nothing joined the private company or took its domain.
    let holders = sqlx::query_scalar!(
        "SELECT company_id FROM crm_domains WHERE team_id = $1 AND domain = 'private.example.com'",
        team,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(holders, [Uuid::from_u128(101)]);
    let companies = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM crm_companies WHERE team_id = $1 AND custom_name = '[dev-verify] Requested company'",
        team,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(companies, Some(0));
    let owner = "macro|record-owner@example.com";
    let (status, conflict) = send(
        &app,
        owner,
        "/companies",
        Some(json!({"name": "[dev-verify] Duplicate", "domain": "private.example.com"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        conflict["message"]
            .as_str()
            .unwrap()
            .contains("already exists")
    );

    let response = app
        .clone()
        .oneshot(
            Request::put(format!("/companies/{}/domains", Uuid::from_u128(102)))
                .header("authorization", format!("Bearer {owner}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"domain": "private.example.com"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let own_conflict: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(own_conflict["companyId"], json!(Uuid::from_u128(101)));
    assert_eq!(own_conflict["companyName"], "[dev-verify] Private company");

    let (status, created) = send(
        &app,
        owner,
        "/companies",
        Some(json!({"name": "[dev-verify] Attributed company"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let id = Uuid::parse_str(created["id"].as_str().unwrap()).unwrap();
    let creator = sqlx::query_scalar!("SELECT created_by FROM crm_companies WHERE id = $1", id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(creator.as_deref(), Some(owner));
}

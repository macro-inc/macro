use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;

const ARTIFACT: &str = "0190f5a0-0000-7000-8000-000000000011";
const OTHER: &str = "0190f5a0-0000-7000-8000-000000000012";
const NOTE: &str = "0190f5a0-0000-7000-8000-000000000013";

fn ava() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap()
}

fn at(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, hour, 0, 0).unwrap()
}

async fn person(pool: &PgPool) {
    person_named(pool, "ava@example.com").await;
}

async fn person_named(pool: &PgPool, email: &str) -> MacroUserIdStr<'static> {
    let macro_user_id = uuid::Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
        macro_user_id,
        email,
        format!("stripe_{macro_user_id}"),
    )
    .execute(pool)
    .await
    .unwrap();
    let user = MacroUserIdStr::try_from(format!("macro|{email}")).unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        user.as_ref(),
        email,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    user
}

async fn join_team(pool: &PgPool, team_id: uuid::Uuid, user: &MacroUserIdStr<'static>) {
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'member')",
        user.as_ref(),
        team_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn document(pool: &PgPool, id: &str, name: &str, file_type: &str) {
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType") VALUES ($1, $2, 'macro|ava@example.com', $3)"#,
        id,
        name,
        file_type,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_consent_is_granted_once_and_can_be_given_again_after_withdrawal(pool: PgPool) {
    person(&pool).await;
    document(&pool, ARTIFACT, "Pipeline", "artifact").await;
    let consents = PgViewerConsents::new(pool.clone());

    assert_eq!(consents.live(ARTIFACT, &ava()).await.unwrap(), None);
    let first = consents.grant(ARTIFACT, &ava(), at(9)).await.unwrap();
    let again = consents.grant(ARTIFACT, &ava(), at(10)).await.unwrap();
    assert_eq!(first, ViewerConsent { granted_at: at(9) });
    assert_eq!(again, first);

    consents.revoke(ARTIFACT, &ava(), at(11)).await.unwrap();
    assert_eq!(consents.live(ARTIFACT, &ava()).await.unwrap(), None);
    consents.revoke(ARTIFACT, &ava(), at(11)).await.unwrap();

    let renewed = consents.grant(ARTIFACT, &ava(), at(12)).await.unwrap();
    assert_eq!(renewed.granted_at, at(12));

    let rows = sqlx::query_scalar!(
        "SELECT count(*) FROM artifact_viewer_consents WHERE document_id = $1",
        ARTIFACT
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, Some(2), "a withdrawn consent stays as the record");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pins_list_live_artifacts_in_pinned_order(pool: PgPool) {
    person(&pool).await;
    document(&pool, ARTIFACT, "Pipeline", "artifact").await;
    document(&pool, OTHER, "Burndown", "artifact").await;
    document(&pool, NOTE, "Notes", "md").await;
    let pins = PgRailPins::new(pool.clone());

    pins.pin(&ava(), OTHER, at(9)).await.unwrap();
    pins.pin(&ava(), ARTIFACT, at(10)).await.unwrap();
    pins.pin(&ava(), ARTIFACT, at(11)).await.unwrap();
    pins.pin(&ava(), NOTE, at(12)).await.unwrap();

    let listed = pins.list(&ava()).await.unwrap();
    assert_eq!(
        listed,
        vec![
            RailPin {
                document_id: OTHER.to_owned(),
                name: "Burndown".to_owned(),
                pinned_at: at(9),
            },
            RailPin {
                document_id: ARTIFACT.to_owned(),
                name: "Pipeline".to_owned(),
                pinned_at: at(10),
            },
        ]
    );

    sqlx::query!(
        r#"UPDATE "Document" SET "deletedAt" = now() WHERE id = $1"#,
        OTHER
    )
    .execute(&pool)
    .await
    .unwrap();
    pins.unpin(&ava(), NOTE).await.unwrap();
    let listed = pins.list(&ava()).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].document_id, ARTIFACT);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_owners_organization_is_the_owners_team(pool: PgPool) {
    person(&pool).await;
    let teammate = person_named(&pool, "bo@example.com").await;
    let outsider = person_named(&pool, "cy@example.com").await;
    document(&pool, ARTIFACT, "Pipeline", "artifact").await;

    // Before the owner has a team, nobody is in their organization.
    assert!(
        !in_owner_organization(&pool, &teammate, ARTIFACT)
            .await
            .unwrap()
    );

    let team_id = uuid::Uuid::now_v7();
    let owner = ava();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Team', $2)",
        team_id,
        owner.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    join_team(&pool, team_id, &owner).await;
    join_team(&pool, team_id, &teammate).await;

    assert!(
        in_owner_organization(&pool, &teammate, ARTIFACT)
            .await
            .unwrap()
    );
    assert!(
        !in_owner_organization(&pool, &outsider, ARTIFACT)
            .await
            .unwrap()
    );
    assert!(
        !in_owner_organization(&pool, &teammate, OTHER)
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_person_keeps_no_more_pins_than_the_list_reads(pool: PgPool) {
    person(&pool).await;
    let pins = PgRailPins::new(pool.clone());
    for index in 0..65u32 {
        let id = format!("0190f5a0-0000-7000-8000-{index:012}");
        document(&pool, &id, "Widget", "artifact").await;
        pins.pin(&ava(), &id, at(1)).await.unwrap();
    }
    let owner = ava();
    let stored = sqlx::query_scalar!(
        "SELECT count(*) FROM artifact_rail_pins WHERE user_id = $1",
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, Some(64));
    assert_eq!(pins.list(&ava()).await.unwrap().len(), 64);
}

fn widget_settings(scene: Option<&str>, props: Value, height: Option<u32>) -> WidgetSettings {
    let Value::Object(props) = props else {
        panic!("props are an object");
    };
    WidgetSettings::new(scene.map(str::to_owned), props, height).unwrap()
}

fn widget_ids(widgets: &[HomeWidget]) -> Vec<&str> {
    widgets
        .iter()
        .map(|widget| widget.document_id.as_str())
        .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn widgets_list_live_artifacts_in_order_with_their_settings(pool: PgPool) {
    person(&pool).await;
    document(&pool, ARTIFACT, "Pipeline", "artifact").await;
    document(&pool, OTHER, "Gone", "artifact").await;
    document(&pool, NOTE, "Notes", "md").await;
    let widgets = PgHomeWidgets::new(pool.clone());

    let settings = widget_settings(
        Some("week"),
        serde_json::json!({"project": "p1", "days": 7, "compact": true}),
        Some(240),
    );
    widgets
        .add(&ava(), ARTIFACT, &settings, at(9))
        .await
        .unwrap();
    widgets
        .add(&ava(), OTHER, &WidgetSettings::default(), at(10))
        .await
        .unwrap();
    widgets
        .add(&ava(), NOTE, &WidgetSettings::default(), at(11))
        .await
        .unwrap();
    // Adding again keeps the first settings and place.
    widgets
        .add(&ava(), ARTIFACT, &WidgetSettings::default(), at(12))
        .await
        .unwrap();
    sqlx::query!(
        r#"UPDATE "Document" SET "deletedAt" = now() WHERE id = $1"#,
        OTHER
    )
    .execute(&pool)
    .await
    .unwrap();

    let listed = widgets.list(&ava()).await.unwrap();
    assert_eq!(
        listed,
        vec![HomeWidget {
            document_id: ARTIFACT.to_owned(),
            name: "Pipeline".to_owned(),
            owner_id: "macro|ava@example.com".to_owned(),
            settings,
            added_at: at(9),
        }]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn widgets_are_updated_reordered_and_removed_but_never_added_by_an_update(pool: PgPool) {
    person(&pool).await;
    for id in [ARTIFACT, OTHER, NOTE] {
        document(&pool, id, "Widget", "artifact").await;
    }
    let widgets = PgHomeWidgets::new(pool.clone());
    assert!(
        !widgets
            .update(&ava(), ARTIFACT, &WidgetSettings::default())
            .await
            .unwrap(),
        "an update never adds a widget"
    );
    assert!(widgets.list(&ava()).await.unwrap().is_empty());

    for (hour, id) in [(9, ARTIFACT), (10, OTHER), (11, NOTE)] {
        widgets
            .add(&ava(), id, &WidgetSettings::default(), at(hour))
            .await
            .unwrap();
    }
    let tall = widget_settings(None, serde_json::json!({}), Some(480));
    assert!(widgets.update(&ava(), OTHER, &tall).await.unwrap());

    // Named ones first, in the order given; the rest keep theirs after them.
    widgets
        .reorder(&ava(), &[NOTE.to_owned(), "not-a-widget".to_owned()])
        .await
        .unwrap();
    let listed = widgets.list(&ava()).await.unwrap();
    assert_eq!(widget_ids(&listed), vec![NOTE, ARTIFACT, OTHER]);
    assert_eq!(listed[2].settings, tall);

    widgets.remove(&ava(), ARTIFACT).await.unwrap();
    widgets.remove(&ava(), ARTIFACT).await.unwrap();
    // A widget added after a reorder goes last.
    widgets
        .add(&ava(), ARTIFACT, &WidgetSettings::default(), at(12))
        .await
        .unwrap();
    assert_eq!(
        widget_ids(&widgets.list(&ava()).await.unwrap()),
        vec![NOTE, OTHER, ARTIFACT]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_person_keeps_no_more_widgets_than_the_list_reads(pool: PgPool) {
    person(&pool).await;
    let widgets = PgHomeWidgets::new(pool.clone());
    let cap = u32::from(MAX_STORED_HOME_WIDGETS);
    for index in 0..=cap {
        let id = format!("0190f5a0-0000-7000-8000-{index:012}");
        document(&pool, &id, "Widget", "artifact").await;
        widgets
            .add(&ava(), &id, &WidgetSettings::default(), at(1))
            .await
            .unwrap();
    }
    assert_eq!(
        widgets.list(&ava()).await.unwrap().len(),
        usize::from(MAX_STORED_HOME_WIDGETS)
    );
}

async fn version(pool: &PgPool, number: i32, publisher: &MacroUserIdStr<'static>, hour: u32) {
    sqlx::query!(
        r#"
        INSERT INTO artifact_versions
            (document_id, number, files, scenes, runtime, declares, user_id, created_at)
        VALUES ($1, $2, '{}', '{}', 'static', '{}', $3, $4)
        "#,
        ARTIFACT,
        number,
        publisher.as_ref(),
        at(hour),
    )
    .execute(pool)
    .await
    .unwrap();
}

/// A consent covers the versions of whoever published the one the person
/// agreed to, and their own; a version anyone else publishes is code they
/// never saw, so the page asks again, and a new grant covers it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_version_someone_else_publishes_asks_again(pool: PgPool) {
    person(&pool).await;
    let ben = person_named(&pool, "ben@example.com").await;
    let cy = person_named(&pool, "cy@example.com").await;
    document(&pool, ARTIFACT, "Pipeline", "artifact").await;
    let consents = PgViewerConsents::new(pool.clone());

    version(&pool, 1, &ben, 8).await;
    consents.grant(ARTIFACT, &ava(), at(9)).await.unwrap();
    // The publisher she agreed to, and she herself, publish on.
    version(&pool, 2, &ben, 10).await;
    version(&pool, 3, &ava(), 11).await;
    assert_eq!(
        consents.live(ARTIFACT, &ava()).await.unwrap(),
        Some(ViewerConsent { granted_at: at(9) })
    );

    // Someone else publishes.
    version(&pool, 4, &cy, 12).await;
    assert_eq!(consents.live(ARTIFACT, &ava()).await.unwrap(), None);

    let again = consents.grant(ARTIFACT, &ava(), at(13)).await.unwrap();
    assert_eq!(again, ViewerConsent { granted_at: at(13) });
    assert_eq!(consents.live(ARTIFACT, &ava()).await.unwrap(), Some(again));
}

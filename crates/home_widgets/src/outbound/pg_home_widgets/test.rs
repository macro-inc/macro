use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use uuid::Uuid;

use super::*;

const ARTIFACT: &str = "0190f5a0-0000-7000-8000-000000000011";
const NOTE: &str = "0190f5a0-0000-7000-8000-000000000012";
const GONE: &str = "0190f5a0-0000-7000-8000-000000000013";
const DATABASE: Uuid = Uuid::from_u128(0x0190f5a0_0000_7000_8000_000000000021);
const TRASHED_DATABASE: Uuid = Uuid::from_u128(0x0190f5a0_0000_7000_8000_000000000022);

fn ava() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap()
}

fn at(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, hour, 0, 0).unwrap()
}

async fn person(pool: &PgPool) {
    let user = ava();
    let macro_user_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
        macro_user_id,
        "ava@example.com",
        format!("stripe_{macro_user_id}"),
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        user.as_ref(),
        "ava@example.com",
        macro_user_id,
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

async fn database(pool: &PgPool, id: Uuid, name: &str) {
    sqlx::query!("INSERT INTO databases (id) VALUES ($1)", id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO database_entities (database_id, name, user_id) VALUES ($1, $2, 'macro|ava@example.com')",
        id,
        name,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn widget_settings(scene: Option<&str>, props: Value, height: Option<u32>) -> WidgetSettings {
    let Value::Object(props) = props else {
        panic!("props are an object");
    };
    WidgetSettings::new(scene.map(str::to_owned), props, height).unwrap()
}

fn widget_ids(widgets: &[HomeWidget]) -> Vec<String> {
    widgets.iter().map(|widget| widget.item.id()).collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn widgets_list_live_documents_and_databases_in_order_with_their_settings(pool: PgPool) {
    person(&pool).await;
    document(&pool, ARTIFACT, "Pipeline", "artifact").await;
    document(&pool, NOTE, "Notes", "md").await;
    document(&pool, GONE, "Gone", "pdf").await;
    database(&pool, DATABASE, "Leads").await;
    database(&pool, TRASHED_DATABASE, "Old leads").await;
    let widgets = PgHomeWidgets::new(pool.clone());

    let settings = widget_settings(
        Some("week"),
        serde_json::json!({"project": "p1", "days": 7, "compact": true}),
        Some(240),
    );
    let artifact = WidgetItem::Document(ARTIFACT.to_owned());
    widgets
        .add(&ava(), &artifact, &settings, at(9))
        .await
        .unwrap();
    for (hour, item) in [
        (10, WidgetItem::Document(NOTE.to_owned())),
        (11, WidgetItem::Document(GONE.to_owned())),
        (12, WidgetItem::Database(DATABASE)),
        (13, WidgetItem::Database(TRASHED_DATABASE)),
    ] {
        widgets
            .add(&ava(), &item, &WidgetSettings::default(), at(hour))
            .await
            .unwrap();
    }
    // Adding again keeps the first settings and place.
    widgets
        .add(&ava(), &artifact, &WidgetSettings::default(), at(14))
        .await
        .unwrap();
    sqlx::query!(
        r#"UPDATE "Document" SET "deletedAt" = now() WHERE id = $1"#,
        GONE
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE database_entities SET trashed_at = now() WHERE database_id = $1",
        TRASHED_DATABASE
    )
    .execute(&pool)
    .await
    .unwrap();

    let listed = widgets.list(&ava()).await.unwrap();
    assert_eq!(
        listed,
        vec![
            HomeWidget {
                item: artifact,
                name: "Pipeline".to_owned(),
                owner_id: "macro|ava@example.com".to_owned(),
                file_type: Some("artifact".to_owned()),
                settings,
                added_at: at(9),
            },
            HomeWidget {
                item: WidgetItem::Document(NOTE.to_owned()),
                name: "Notes".to_owned(),
                owner_id: "macro|ava@example.com".to_owned(),
                file_type: Some("md".to_owned()),
                settings: WidgetSettings::default(),
                added_at: at(10),
            },
            HomeWidget {
                item: WidgetItem::Database(DATABASE),
                name: "Leads".to_owned(),
                owner_id: "macro|ava@example.com".to_owned(),
                file_type: None,
                settings: WidgetSettings::default(),
                added_at: at(12),
            },
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_widget_goes_with_its_deleted_item(pool: PgPool) {
    person(&pool).await;
    document(&pool, NOTE, "Notes", "md").await;
    database(&pool, DATABASE, "Leads").await;
    let widgets = PgHomeWidgets::new(pool.clone());
    for item in [
        WidgetItem::Document(NOTE.to_owned()),
        WidgetItem::Database(DATABASE),
    ] {
        widgets
            .add(&ava(), &item, &WidgetSettings::default(), at(9))
            .await
            .unwrap();
    }

    sqlx::query!(r#"DELETE FROM "Document" WHERE id = $1"#, NOTE)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!(
        "DELETE FROM database_entities WHERE database_id = $1",
        DATABASE
    )
    .execute(&pool)
    .await
    .unwrap();

    let user = ava();
    let stored = sqlx::query_scalar!(
        "SELECT count(*) AS \"count!\" FROM home_widgets WHERE user_id = $1",
        user.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn widgets_are_updated_reordered_and_removed_but_never_added_by_an_update(pool: PgPool) {
    person(&pool).await;
    document(&pool, ARTIFACT, "Widget", "artifact").await;
    document(&pool, NOTE, "Widget", "md").await;
    database(&pool, DATABASE, "Widget").await;
    let database_id = DATABASE.to_string();
    let widgets = PgHomeWidgets::new(pool.clone());
    assert!(
        !widgets
            .update(&ava(), ARTIFACT, &WidgetSettings::default())
            .await
            .unwrap(),
        "an update never adds a widget"
    );
    assert!(widgets.list(&ava()).await.unwrap().is_empty());

    for (hour, item) in [
        (9, WidgetItem::Document(ARTIFACT.to_owned())),
        (10, WidgetItem::Document(NOTE.to_owned())),
        (11, WidgetItem::Database(DATABASE)),
    ] {
        widgets
            .add(&ava(), &item, &WidgetSettings::default(), at(hour))
            .await
            .unwrap();
    }
    let tall = widget_settings(None, serde_json::json!({}), Some(480))
        .with_size(Some(WidgetSize::new(2, 6).unwrap()));
    assert!(widgets.update(&ava(), NOTE, &tall).await.unwrap());

    // Named ones first, in the order given; the rest keep theirs after them.
    widgets
        .reorder(&ava(), &[database_id.clone(), "not-a-widget".to_owned()])
        .await
        .unwrap();
    let listed = widgets.list(&ava()).await.unwrap();
    assert_eq!(
        widget_ids(&listed),
        vec![database_id.as_str(), ARTIFACT, NOTE]
    );
    assert_eq!(listed[2].settings, tall);

    // Clearing the size fits the widget to its content again.
    let fitted = tall.clone().with_size(None);
    assert!(widgets.update(&ava(), NOTE, &fitted).await.unwrap());
    let listed = widgets.list(&ava()).await.unwrap();
    assert_eq!(listed[2].settings, fitted);

    widgets.remove(&ava(), ARTIFACT).await.unwrap();
    widgets.remove(&ava(), ARTIFACT).await.unwrap();
    // A widget added after a reorder goes last.
    widgets
        .add(
            &ava(),
            &WidgetItem::Document(ARTIFACT.to_owned()),
            &WidgetSettings::default(),
            at(12),
        )
        .await
        .unwrap();
    assert_eq!(
        widget_ids(&widgets.list(&ava()).await.unwrap()),
        vec![database_id.as_str(), NOTE, ARTIFACT]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_person_keeps_no_more_widgets_than_the_list_reads(pool: PgPool) {
    person(&pool).await;
    let widgets = PgHomeWidgets::new(pool.clone());
    let cap = u32::from(MAX_STORED_HOME_WIDGETS);
    for index in 0..=cap {
        let id = format!("0190f5a0-0000-7000-8000-{index:012}");
        document(&pool, &id, "Widget", "md").await;
        widgets
            .add(
                &ava(),
                &WidgetItem::Document(id),
                &WidgetSettings::default(),
                at(1),
            )
            .await
            .unwrap();
    }
    assert_eq!(
        widgets.list(&ava()).await.unwrap().len(),
        usize::from(MAX_STORED_HOME_WIDGETS)
    );
}

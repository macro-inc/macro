use super::*;

const OWNER: &str = "macro|index-names-owner@example.com";

async fn insert_inbox(pool: &Pool<Postgres>) -> Uuid {
    let link_id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
        VALUES ($1, $2, $2, $3, 'GMAIL')
        "#,
        link_id,
        OWNER,
        format!("{link_id}@example.com"),
    )
    .execute(pool)
    .await
    .unwrap();
    link_id
}

async fn insert_event(
    pool: &Pool<Postgres>,
    link_id: Uuid,
    organizer_email: Option<&str>,
    organizer_name: Option<&str>,
) -> Uuid {
    let event_id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO calendar_events (
            id, owner_id, source_link_id, ical_uid, title, canonical_source_kind,
            organizer_email, organizer_name, starts_at, ends_at
        )
        VALUES ($1, $2, $3, $4, 'Design review', 'google', $5, $6, now(), now() + interval '1 hour')
        "#,
        event_id,
        OWNER,
        link_id,
        event_id.to_string(),
        organizer_email,
        organizer_name,
    )
    .execute(pool)
    .await
    .unwrap();
    event_id
}

async fn insert_guest(pool: &Pool<Postgres>, event_id: Uuid, email: &str, name: Option<&str>) {
    sqlx::query!(
        "INSERT INTO calendar_event_attendees (event_id, email, display_name) VALUES ($1, $2, $3)",
        event_id,
        email,
        name,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_contact(pool: &Pool<Postgres>, link_id: Uuid, email: &str, name: &str) {
    sqlx::query!(
        "INSERT INTO email_contacts (id, link_id, email_address, name) VALUES ($1, $2, $3, $4)",
        Uuid::now_v7(),
        link_id,
        email,
        name,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_profile(pool: &Pool<Postgres>, email: &str, first_name: &str, last_name: &str) {
    let macro_user_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        macro_user_id,
        email,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO macro_user_info (macro_user_id, first_name, last_name) VALUES ($1, $2, $3)",
        macro_user_id,
        first_name,
        last_name,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names
}

fn strings(names: &[&str]) -> Vec<String> {
    sorted(names.iter().map(ToString::to_string).collect())
}

#[sqlx::test]
async fn names_come_from_the_invitation_the_inbox_and_macro_profiles(pool: Pool<Postgres>) {
    let inbox = insert_inbox(&pool).await;
    let other_inbox = insert_inbox(&pool).await;
    let event = insert_event(&pool, inbox, Some("Wren@Example.com"), Some("Wren H")).await;
    insert_guest(&pool, event, "wren@example.com", Some("Wren Halloway")).await;
    insert_guest(&pool, event, "juno@example.com", None).await;
    insert_guest(&pool, event, "kai@example.com", Some("  ")).await;
    insert_guest(&pool, event, "jo@example.com", Some("Jo@Example.com")).await;
    insert_contact(&pool, inbox, "wren@example.com", "Wren (work)").await;
    insert_contact(&pool, inbox, "juno@example.com", "Juno Petrakis").await;
    insert_contact(
        &pool,
        other_inbox,
        "kai@example.com",
        "Kai From Another Inbox",
    )
    .await;
    insert_profile(&pool, "kai@example.com", "Kai", "N/A").await;

    let indexed = get_calendar_event_for_index(&pool, event)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        sorted(indexed.organizer_names),
        strings(&["Wren (work)", "Wren H", "Wren Halloway"]),
    );
    assert_eq!(
        sorted(indexed.attendee_names),
        strings(&["Juno Petrakis", "Kai", "Wren (work)", "Wren Halloway"]),
    );
    assert_eq!(
        indexed.attendee_emails,
        strings(&[
            "jo@example.com",
            "juno@example.com",
            "kai@example.com",
            "wren@example.com"
        ]),
    );
}

#[sqlx::test]
async fn an_event_nobody_named_has_no_names(pool: Pool<Postgres>) {
    let inbox = insert_inbox(&pool).await;
    let event = insert_event(&pool, inbox, Some("nobody@example.com"), None).await;
    insert_guest(&pool, event, "someone@example.com", None).await;

    let indexed = get_calendar_event_for_index(&pool, event)
        .await
        .unwrap()
        .unwrap();

    assert!(indexed.organizer_names.is_empty());
    assert!(indexed.attendee_names.is_empty());
}

#[sqlx::test]
async fn an_organizer_without_an_address_keeps_their_name(pool: Pool<Postgres>) {
    let inbox = insert_inbox(&pool).await;
    let event = insert_event(&pool, inbox, None, Some("Wren Halloway")).await;

    let indexed = get_calendar_event_for_index(&pool, event)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(indexed.organizer_names, strings(&["Wren Halloway"]));
}

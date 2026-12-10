use super::*;

mod durable;
mod send_window;
use email_core::{
    models::{ContactInfo, CreateDraftInput, EmailErr, Link},
    senders::{EmailSenderProvider, SendAsAddress, SendAsFuture},
};

struct Provider;
impl EmailSenderProvider for Provider {
    fn send_as<'a>(&'a self, link: &'a Link, _refresh: bool) -> SendAsFuture<'a> {
        Box::pin(async move {
            if link.id != inbox_id() {
                return Ok(vec![]);
            }
            Ok(vec![SendAsAddress {
                email_address: EmailStr::try_from("resident@example.com".to_owned()).unwrap(),
                display_name: Some("Property manager".to_owned()),
                verified: true,
            }])
        })
    }
}

fn inbox_id() -> Uuid {
    Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa").unwrap()
}
fn actor() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user1@test.com").unwrap()
}

fn draft() -> CreateDraftInput {
    CreateDraftInput {
        frozen_signature_html: None,
        draft_generation: 0,
        sender_email: Some(EmailStr::try_from("resident@example.com".to_owned()).unwrap()),
        db_id: Some(macro_uuid::generate_uuid_v7()),
        provider_id: None,
        replying_to_id: None,
        provider_thread_id: None,
        thread_db_id: Some(macro_uuid::generate_uuid_v7()),
        subject: "Alias delivery".to_owned(),
        to: vec![ContactInfo {
            email: "alice@example.com".to_owned(),
            name: None,
            photo_url: None,
        }],
        cc: vec![],
        bcc: vec![],
        body_text: Some("Hello".to_owned()),
        body_html: None,
        body_macro: None,
        body_markdown: None,
        headers_json: None,
        send_time: None,
        include_signature: Some(false),
        actor: None,
        draft_client_binding: None,
        thread_client_binding: None,
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn sender_survives_save_reopen_and_delivery_and_cannot_leak_to_another_inbox(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let service = super::thread_unread::service(pool.clone()).with_sender_provider(Provider);
    let input = draft();
    let saved = service
        .save_draft_for_user_impl(actor(), Some(inbox_id()), input.clone())
        .await?;
    assert_eq!(saved.sender.email, "resident@example.com");
    assert_eq!(saved.sender.name.as_deref(), Some("Property manager"));
    // The worker reads this same persisted contact when constructing MIME From.
    let (_, sender) =
        email_db_client::messages::get::get_message_to_send(&pool, saved.draft.db_id, inbox_id())
            .await?;
    assert_eq!(sender.email, "resident@example.com");

    let second_inbox = Uuid::parse_str("cccccccc-cccc-cccc-cccc-cccccccccccc")?;
    assert!(matches!(
        service
            .save_draft_for_user_impl(actor(), Some(second_inbox), input.clone())
            .await,
        Err(EmailErr::InvalidSender)
    ));
    // Rejected sender changes must not delete/move the original draft.
    let unchanged = service
        .email_repo()
        .get_simple_message(saved.draft.db_id, &[inbox_id()])
        .await?
        .unwrap();
    assert_eq!(unchanged.link_id, inbox_id());

    let sent = service
        .send_message_for_user_impl(actor(), Some(inbox_id()), input.clone())
        .await?;
    assert_eq!(sent.db_id, saved.draft.db_id);
    assert_eq!(sent.thread_db_id, saved.draft.thread_db_id);
    let (_, sender) =
        email_db_client::messages::get::get_message_to_send(&pool, sent.db_id, inbox_id()).await?;
    assert_eq!(sender.email, "resident@example.com");
    assert!(
        service
            .send_message_for_user_impl(actor(), Some(inbox_id()), input)
            .await
            .is_err(),
        "replayed delivery must not enqueue a second message"
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn a_send_carries_the_signature_of_its_from_address(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::query!(
        "INSERT INTO email_settings (link_id, signature) VALUES ($1, '<p>Inbox signature</p>')",
        inbox_id()
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_alias_signatures (link_id, email_address, signature) VALUES ($1, 'resident@example.com', '<p>Resident signature</p>')",
        inbox_id()
    )
    .execute(&pool)
    .await?;
    let service = super::thread_unread::service(pool.clone()).with_sender_provider(Provider);
    let send = |sender: Option<&str>| {
        let mut input = draft();
        input.sender_email = sender.map(|email| EmailStr::try_from(email.to_owned()).unwrap());
        input.body_html = Some(base64_html("<p>Hello</p>"));
        input.include_signature = None;
        service.send_message_for_user_impl(actor(), Some(inbox_id()), input)
    };
    let stored = |id: Uuid| {
        sqlx::query!(
            "SELECT body_html_sanitized, body_text FROM email_messages WHERE id = $1",
            id
        )
        .fetch_one(&pool)
    };

    let alias = stored(send(Some("resident@example.com")).await?.db_id).await?;
    let html = alias.body_html_sanitized.unwrap_or_default();
    assert!(html.contains("Resident signature"), "got: {html}");
    assert!(!html.contains("Inbox signature"), "got: {html}");
    assert_eq!(
        alias.body_text.as_deref(),
        Some("Hello\n\nResident signature")
    );

    let own = stored(send(None).await?.db_id).await?;
    let html = own.body_html_sanitized.unwrap_or_default();
    assert!(html.contains("Inbox signature"), "got: {html}");
    assert!(!html.contains("Resident signature"), "got: {html}");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn an_alias_without_its_own_signature_sends_the_inbox_signature(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::query!(
        "INSERT INTO email_settings (link_id, signature) VALUES ($1, '<p>Inbox signature</p>')",
        inbox_id()
    )
    .execute(&pool)
    .await?;
    let service = super::thread_unread::service(pool.clone()).with_sender_provider(Provider);
    let mut input = draft();
    input.body_html = Some(base64_html("<p>Hello</p>"));
    input.include_signature = None;
    let sent = service
        .send_message_for_user_impl(actor(), Some(inbox_id()), input)
        .await?;
    let html = sqlx::query_scalar!(
        "SELECT body_html_sanitized FROM email_messages WHERE id = $1",
        sent.db_id
    )
    .fetch_one(&pool)
    .await?
    .unwrap_or_default();
    assert!(html.contains("Inbox signature"), "got: {html}");
    Ok(())
}

fn base64_html(html: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(html)
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn send_rejects_an_inaccessible_inbox(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let service = super::thread_unread::service(pool).with_sender_provider(Provider);
    let stranger = MacroUserIdStr::try_from_email("stranger@example.com")?;
    assert!(matches!(
        service
            .send_message_for_user_impl(stranger, Some(inbox_id()), draft())
            .await,
        Err(EmailErr::InboxNotFound)
    ));
    Ok(())
}

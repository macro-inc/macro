use super::*;
use crate::domain::{
    markdown_body::{MarkdownBodyRenderer, RenderMarkdownFuture, RenderedMarkdownBody},
    models::{ContactInfo, CreateDraftInput},
};

const MARKDOWN: &str = "1. **First** step\n2. Second step\n";
const TEXT: &str = "First step\n\nSecond step";

/// Answers with the HTML the lexical service exports for [`MARKDOWN`].
struct Renderer;
impl MarkdownBodyRenderer for Renderer {
    fn render<'a>(&'a self, markdown: &'a str) -> RenderMarkdownFuture<'a> {
        Box::pin(async move {
            assert_eq!(markdown, MARKDOWN);
            Ok(RenderedMarkdownBody {
                html: concat!(
                    r#"<ol><li value="1"><b><strong style="white-space: pre-wrap;">First</strong></b>"#,
                    r#"<span style="white-space: pre-wrap;"> step</span></li>"#,
                    r#"<li value="2"><span style="white-space: pre-wrap;">Second step</span></li></ol>"#,
                )
                .to_owned(),
                text: TEXT.to_owned(),
            })
        })
    }
}

fn inbox_id() -> Uuid {
    Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa").unwrap()
}

fn markdown_message() -> CreateDraftInput {
    CreateDraftInput {
        frozen_signature_html: None,
        draft_generation: 0,
        sender_email: None,
        db_id: Some(macro_uuid::generate_uuid_v7()),
        provider_id: None,
        replying_to_id: None,
        provider_thread_id: None,
        thread_db_id: Some(macro_uuid::generate_uuid_v7()),
        subject: "Steps".to_owned(),
        to: vec![ContactInfo {
            email: "alice@example.com".to_owned(),
            name: None,
            photo_url: None,
        }],
        cc: vec![],
        bcc: vec![],
        body_text: None,
        body_html: None,
        body_macro: None,
        body_markdown: Some(MARKDOWN.to_owned()),
        headers_json: None,
        send_time: None,
        include_signature: Some(false),
        actor: None,
        draft_client_binding: None,
        thread_client_binding: None,
    }
}

async fn stored_body(pool: &PgPool, id: Uuid) -> anyhow::Result<(String, String)> {
    let (message, _) =
        email_db_client::messages::get::get_message_to_send(pool, id, inbox_id()).await?;
    Ok((
        message.body_text.unwrap_or_default(),
        message.body_html.unwrap_or_default(),
    ))
}

fn assert_rendered(text: &str, html: &str) {
    assert_eq!(text, TEXT);
    assert!(html.contains("<ol>"), "got: {html}");
    assert!(html.contains("<li"), "got: {html}");
    assert!(html.contains("<strong"), "got: {html}");
    assert!(!html.contains("**"), "got: {html}");
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn a_draft_saved_with_a_markdown_body_stores_its_rendered_parts(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let service = super::thread_unread::service(pool.clone()).with_markdown_renderer(Renderer);

    let saved = service
        .save_draft_for_user_impl(
            inbox_owner(&pool).await,
            Some(inbox_id()),
            markdown_message(),
        )
        .await?;

    let (text, html) = stored_body(&pool, saved.draft.db_id).await?;
    assert_rendered(&text, &html);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn a_message_sent_with_a_markdown_body_stores_its_rendered_parts(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let service = super::thread_unread::service(pool.clone()).with_markdown_renderer(Renderer);

    let sent = service
        .send_message_for_user_impl(
            inbox_owner(&pool).await,
            Some(inbox_id()),
            markdown_message(),
        )
        .await?;

    let (text, html) = stored_body(&pool, sent.db_id).await?;
    assert_rendered(&text, &html);
    Ok(())
}

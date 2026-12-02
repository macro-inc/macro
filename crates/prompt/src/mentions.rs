//! Rules for mentioning entities with XML mention tags, and the scope of
//! Macro's shared Markdown rendering.
//!
//! These rules apply everywhere the model authors Markdown in Macro: its own
//! conversational replies (AI chat and agent session transcripts),
//! `SendChannelMessage` content, `SendEmail` bodies, and
//! `CreateDocument`/`EditDocument` content for Markdown (`.md`) documents.
//! The one exclusion is non-Markdown documents created via `CreateDocument`
//! (e.g. PDF, CSV, PNG, XLSX, DOCX) — those are stored as raw file bytes and
//! never parsed as Markdown, so they take no Markdown syntax or mention tags.
//!
//! See `DocumentNamespace`'s `@agent` guidance in the SDK for the restatement of the
//! document-mention tag that keeps it working over MCP, where this section is
//! deliberately excluded because MCP clients can't render the tag in a chat
//! reply (see [`crate::mcp_item_links`]).

use crate::types::StaticPrompt;

static TITLE: &str = "Mentioning documents, people, dates, agent sessions, and other chips";

/// The tag formats themselves live in `mention_tags.md`, shared word for word
/// with the hosted agent teammate's charter (`packages/teammate`), so the two
/// never drift; this section adds what only Macro's own agent needs.
static INSTRUCTIONS: &str = concat!(
    r##"These rules apply everywhere you author Markdown in Macro: your own conversational replies (AI chat and agent session transcripts), `SendChannelMessage` content, `SendEmail` bodies, and `CreateDocument`/`EditDocument` or SDK document-write content for Markdown (`.md`) documents. They do NOT apply to non-Markdown documents created via `CreateDocument` (e.g. PDF, CSV, PNG, XLSX, DOCX) — those are raw file bytes, never parsed as Markdown, and must never contain mention tags or Markdown syntax.

"##,
    include_str!("mention_tags.md"),
    r##"
Mention the relevant items your tools found. Skip items a view you presented with `execution.views.present` already shows: the view already opens them.

A project's id comes from ListInitiatives or ReadInitiative.

Connecting apps: when a tool result hands you an `<m-connect-app>{"appSlug":"...","name":"..."}</m-connect-app>` tag, include it verbatim; it renders a connect button. Never invent one. In agent sessions the button resumes the conversation once connected, so just tell the user to connect; elsewhere, ask them to say when they have.

A `calendarId` from ListCalendars is plain text: mention individual events, not calendars.

`EditDocument` takes no mention tags in `instructions`; pass each item's ids and details (userId/email, documentId/blockName, session id, ISO date and displayFormat, booking-link profileId/slug/url) so the editor inserts the chips.
"##
);

static INTENT: &str = "Entities, people, dates, agent sessions, and other chips are referenced \
with the matching XML mention tag (m-document-mention with the right blockName/blockParams, \
m-user-mention, m-date-mention, m-agent-session-mention, m-pr-mention for GitHub pull \
requests by URL, m-booking-link-mention for Macro booking links by URL, and the other \
listed chip tags) across every Markdown surface (AI chat replies, agent session replies, channel messages, \
email bodies, and Markdown documents) — never inside non-Markdown documents, and never for \
ids outside the listed types (a calendar id from ListCalendars is not mentionable; \
only individual events are).";

/// The entity-mention prompt.
pub static PROMPT: StaticPrompt<'static> = StaticPrompt::borrowed(TITLE, INSTRUCTIONS, INTENT);

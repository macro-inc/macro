---
pr: 13836
title: "fix(email): render an agent's Markdown draft body before it is saved"
date: 2026-12-04
area: "email"
crates:
  - "docs"
  - "email"
  - "email_service"
  - "graphql_email"
  - "sdk"
  - "sdk-mcp"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-email/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/apiDraftInput.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/apiDraftInputBodyMarkdown.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/apiDraftInputBodyText.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain.rs"
  - "crates/email/src/domain/event_forward.rs"
  - "crates/email/src/domain/markdown_body.rs"
  - "crates/email/src/domain/models/draft.rs"
  - "crates/email/src/domain/models/error.rs"
  - "crates/email/src/domain/service.rs"
  - "crates/email/src/domain/service/attachments/test.rs"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/domain/service/draft/test.rs"
  - "crates/email/src/domain/service/senders/test.rs"
  - "crates/email/src/domain/service/user/test.rs"
  - "crates/email/src/inbound/axum/api_types/draft.rs"
  - "crates/email/src/inbound/axum/api_types/send.rs"
  - "crates/email/src/inbound/axum/draft_router.rs"
  - "crates/email/src/inbound/axum/send_router.rs"
  - "crates/email/src/inbound/axum/send_router/test.rs"
  - "crates/email/src/inbound/toolset/send_email.rs"
  - "crates/email/src/outbound.rs"
  - "crates/email/src/outbound/email_pg_repo/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/crm_scope_dynamic_query/scope_tree.rs"
  - "crates/email/src/outbound/email_pg_repo/test/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/test/markdown_body.rs"
  - "crates/email/src/outbound/email_pg_repo/test/scheduled.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt.rs"
  - "crates/email/src/outbound/email_pg_repo/test/senders.rs"
  - "crates/email/src/outbound/email_pg_repo/test/sending_inbox.rs"
  - "crates/email/src/outbound/email_pg_repo/test/shared_thread_reply.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_archive.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_unread.rs"
  - "crates/email/src/outbound/lexical_markdown_renderer.rs"
  - "crates/graphql_email/src/mutation.rs"
  - "docs/architecture/email.md"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/README.md"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/src/entities/email/draft.ts"
  - "packages/sdk/tests/backlog-entities.test.ts"
  - "postmortems/2026/2026-12-04-pr13836-render-an-agents-markdown-draft-body-before-it-is-saved.md"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/composition/api.rs"
  - "services/email_service/src/outbound/scheduled_delivery/content/test.rs"
severity: user-facing
source: written
---

# fix(email): render an agent's Markdown draft body before it is saved

[#13836](https://github.com/macro-inc/macro/pull/13836), merged 2026-12-04.

## Symptom

An email an agent had saved as a draft and then sent on a schedule reached
its recipient with raw Markdown in it: `**` around bold words and bare list
markers, with no HTML part.

## Root cause

The SDK's `createDraft` and `EmailDraft.update` offered only `bodyText`,
`bodyHtml` and `bodyMacro`. Agents write Markdown, so they passed it as
`bodyText`, which the draft route stores and sends verbatim. Only the
confirmed send (`SendEmail` / `SendConfirmedEmail`, through `render_body`)
renders Markdown through the lexical service; the draft route had no field
that asked for it, and nothing said `bodyText` is sent as typed.

## Fix

The draft input takes `body_markdown` (`bodyMarkdown` in the SDK). Before a
message is stored, the email domain renders it into `body_html` and
`body_text` through a `MarkdownBodyRenderer` port. Its adapter is the lexical
client, making the same call `render_body` makes, wired in `email_service`.
A draft and a confirmed send of the same Markdown therefore produce the same
email. The send route shares the input type and renders the field the same
way. The `bodyText` docs now say it is sent verbatim and point to
`bodyMarkdown`.

## How it was found

A report of an email that went out with Markdown showing. The message had
been sent from a saved draft by its scheduled send, not by a confirmed send.

## Prevention

`crates/email/src/outbound/email_pg_repo/test/markdown_body.rs` saves a
draft, and sends a message, with a Markdown body, then reads the stored HTML
(a real list and bold) and plain text back. Both tests fail without the
render step. Unit tests in `crates/email/src/domain/service/draft/test.rs`
refuse a Markdown body mixed with another body, and refuse it on a host with
no renderer. `crates/email/src/inbound/axum/send_router/test.rs` checks that
both routes carry `body_markdown` to the domain and answer a failed render
with 502. The SDK test sends `body_markdown` unrendered.

## Prior art

- [#2432](https://github.com/macro-inc/macro/pull/2432): raw Markdown in AI-sent email, fixed by sending an HTML body; each agent entry point needs its own conversion.
- [#6280](https://github.com/macro-inc/macro/pull/6280): added `render_body` and `LexicalClient::markdown_to_html` for the SendEmail tool; the draft route was a second entry point without it.

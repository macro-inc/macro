---
pr: 6858
title: "fix(documents): read ReadContent comments from the message tables"
date: 2026-09-23
area: "documents"
crates:
  - "ai_tools"
  - "docs"
  - "document_cognition_service"
  - "documents"
  - "github"
  - "mcp_service"
  - "web"
paths:
  - ".sqlx/query-6ff2b4ae4df25f6fe125338e274f4149fe8829da208e8689ccd7e2154e8d7136.json"
  - ".sqlx/query-d0a3d7eadc0e7d5d469f5ae755561b859efa9b55a2b085a1f564b42024be3e92.json"
  - "Cargo.lock"
  - "apps/docs/AI/mcp/tools/read-content.mdx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/ai_tools/src/lib.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/documents/Cargo.toml"
  - "crates/documents/fixtures/document_pdf_comments_and_highlights.sql"
  - "crates/documents/src/domain.rs"
  - "crates/documents/src/domain/comments.rs"
  - "crates/documents/src/domain/comments/test.rs"
  - "crates/documents/src/domain/models.rs"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/domain/service.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/documents/src/inbound/toolset.rs"
  - "crates/documents/src/inbound/toolset/edit_document/test.rs"
  - "crates/documents/src/inbound/toolset/read_content.rs"
  - "crates/documents/src/outbound.rs"
  - "crates/documents/src/outbound/lexical_comment_marks.rs"
  - "crates/documents/src/outbound/pg_document_repo.rs"
  - "crates/documents/src/outbound/pg_document_repo/tests.rs"
  - "crates/github/src/domain/service/sync/test.rs"
  - "services/document_cognition_service/src/api/context/test.rs"
  - "services/document_cognition_service/src/main.rs"
  - "services/mcp_service/src/context.rs"
severity: user-facing
source: backfilled
---

# fix(documents): read ReadContent comments from the message tables

[#6858](https://github.com/macro-inc/macro/pull/6858), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- New documents domain use case `domain::comments` (`DocumentComments` / `DocumentCommentReader`). It pages the document's message timeline (newest first, 100 per page), loads the full thread with `get_thread` only when the timeline preview doesn't already hold every reply, and returns threads oldest first. A document returns at most 500 threads, keeping the newest.
- Inline anchors use the live-document mark lookup from #6827 (lexical `/comment-mark`) through a documents-owned `CommentMarks` port with a `LexicalCommentMarks` outbound adapter. Lookups run 8 at a time. If a lookup fails, the snapshot captured when the comment was written (#6793) is used and the read still succeeds.
- `DocumentToolContext::new` takes an `Arc<dyn MessageReader>`. The composition roots (ai_tools, mcp_service, document_cognition_service) pass `ai_tools::message_reader(pool)`, a read-only `MessageService` with no event publisher, exposed only as `MessageReader`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/documents/src/inbound/axum_router/tests.rs`
- `crates/documents/src/outbound/pg_document_repo/tests.rs`

## Prior art

_not recorded_

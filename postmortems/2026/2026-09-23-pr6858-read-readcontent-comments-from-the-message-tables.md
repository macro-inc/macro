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
source: enriched
---

# fix(documents): read ReadContent comments from the message tables

[#6858](https://github.com/macro-inc/macro/pull/6858), merged 2026-09-23.

## Symptom

`ReadContent` returned an empty comments array for documents that had comments.

## Root cause

The document tool still queried the legacy `Thread` table after comments moved into shared message tables.

## Fix

`documents/src/domain/comments.rs` uses `MessageReader` to fetch the document timeline and any missing thread replies. It resolves inline marks through the live document lookup, falls back to the saved anchor text, and the tool composition roots supply the shared reader.

## How it was found

_not recorded_

## Prevention

`crates/documents/src/domain/comments/test.rs` adds coverage for the shared-message comment reader.

## Prior art

- [#6433](https://github.com/macro-inc/macro/pull/6433): Part of the document comment migration to shared messages.
- [#6437](https://github.com/macro-inc/macro/pull/6437): Continued the move to shared message tables.
- [#6827](https://github.com/macro-inc/macro/pull/6827): Introduced the live comment mark lookup reused by the reader.
- [#6793](https://github.com/macro-inc/macro/pull/6793): Added the saved anchor snapshot used as a fallback.

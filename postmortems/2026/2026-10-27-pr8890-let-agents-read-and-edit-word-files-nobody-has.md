---
pr: 8890
title: "fix(documents): let agents read and edit Word files nobody has opened"
date: 2026-10-27
area: "documents"
crates:
  - "agent_harness_service"
  - "ai_tools"
  - "collaboration"
  - "docs"
  - "documents"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/docs/AI/mcp/tools/read-word-document.mdx"
  - "apps/web/src/features/block-write/core/docx-loro.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/documents/AGENTS.md"
  - "crates/documents/Cargo.toml"
  - "crates/documents/src/domain/word_document.rs"
  - "crates/documents/src/domain/word_document/seed.rs"
  - "crates/documents/src/domain/word_document/seed/test.rs"
  - "crates/documents/src/domain/word_document/test.rs"
  - "crates/documents/src/inbound/toolset.rs"
  - "crates/documents/src/inbound/toolset/word_document.rs"
  - "crates/documents/src/outbound/s3_document_files.rs"
  - "docs/agent-guide/documents.md"
  - "packages/collaboration/src/docx/agent.test.ts"
  - "packages/collaboration/src/docx/agent.ts"
  - "services/agent_harness_service/src/cognition/server.rs"
severity: user-facing
source: enriched
---

# fix(documents): let agents read and edit Word files nobody has opened

[#8890](https://github.com/macro-inc/macro/pull/8890), merged 2026-10-27.

## Symptom

Agents could not read or edit an uploaded Word file until someone opened it in the web editor.

## Root cause

Word tools targeted the collaborative copy in Sync Service, but only the web editor initialized that copy.

## Fix

`WordDocumentService::ensure_live_copy` checks for a live copy before the worker call. When missing, it loads the original DOCX parts and uses `word_document/seed.rs` to initialize a Loro snapshot with the same structure as the web editor. It rechecks existence if another initializer wins the race.

## How it was found

_not recorded_

## Prevention

`crates/documents/src/domain/word_document/seed/test.rs` and `word_document/test.rs` cover snapshot generation and opening a document without a live copy.

## Prior art

None found.

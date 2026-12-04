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
source: backfilled
---

# fix(documents): let agents read and edit Word files nobody has opened

[#8890](https://github.com/macro-inc/macro/pull/8890), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

`ReadWordDocument` and `EditWordDocument` work on a .docx's live collaborative copy in the sync service. Only the web editor created that copy, when someone opened the file. So an agent that had just duplicated an upload, or was handed one nobody had opened, could not touch it. It had to ask the user to open the file and come back. In practice "make a French copy of this agreement" stopped after the duplicate, with every read and edit failing until the user opened the copy by hand.

## Fix

Before calling the editing worker, the Word document service makes sure a live copy exists:

```
ReadWordDocument / EditWordDocument
  └─ WordDocumentService::run
       ├─ sync.exists(doc)? ── yes ──────────────────────────────┐
       │        no                                               │
       ├─ files.original(doc)   stored BOM parts → .docx (path order, like /export)
       ├─ seed_snapshot(docx)   docx_engine collab_state → Loro snapshot
       ├─ sync.initialize(doc)  lost the race? re-check exists, carry on
       └─ editing worker  ◄──────────────────────────────────────┘
```

The seed is the same Loro document the web editor writes in `writeCollabState`: the same containers, non-expanding text marks and `formatVersion`. The engine assigns block ids in document order, so the backend and any browser derive identical ids. If an editor seeds the file at the same moment, either snapshot is correct.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/collaboration/src/docx/agent.test.ts`

## Prior art

_not recorded_

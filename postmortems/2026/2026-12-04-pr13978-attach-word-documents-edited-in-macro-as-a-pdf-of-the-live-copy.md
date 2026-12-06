---
pr: 13978
title: "fix(email): attach Word documents edited in Macro as a PDF of the live copy"
date: 2026-12-04
area: "email"
crates:
  - "ai_tools"
  - "documents"
  - "github"
paths:
  - "crates/ai_tools/src/build_context.rs"
  - "crates/ai_tools/src/email_attachments.rs"
  - "crates/documents/AGENTS.md"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/domain/service.rs"
  - "crates/documents/src/domain/service/tests.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/documents/src/inbound/toolset/edit_document/test.rs"
  - "crates/documents/src/outbound.rs"
  - "crates/documents/src/outbound/convert_word_pdf.rs"
  - "crates/github/src/domain/service/sync/test.rs"
  - "postmortems/2026/2026-12-04-pr13978-attach-word-documents-edited-in-macro-as-a-pdf-of-the-live-copy.md"
severity: user-facing
source: written
---

# fix(email): attach Word documents edited in Macro as a PDF of the live copy

[#13978](https://github.com/macro-inc/macro/pull/13978), merged 2026-12-04.

## Symptom

An agent's email with a Word document attached carried the PDF of the original upload, without the edits made in Macro.

## Root cause

Edits to an uploaded `.docx` live only in its collaborative room in
sync-service (`wordBlocks`/`wordParts`). Nothing writes them back to the
document's stored parts, converted PDF or extracted text, and the server
readers read only those; only the Word AI tools and the browser editor read
the room. The attachment was the PDF converted once from the upload.

## Fix

Behind the same flag, the attachment is a PDF rendered from the room's
`.docx` through the convert service's existing conversion; it stays a PDF.

## How it was found

Code reading while designing server-side reads of Office documents
(MACRO-8024): every server reader of an uploaded Word document was traced to
its source.

## Prevention

A service test renders a room with a second peer's edits and checks the
`.docx` handed to the converter has them; it fails without the fix.

## Prior art

- #8890: added the server-side seed of a Word room from the upload; this is
  the other half, reading the room back out.
- #8372: an export's cache key must change with its content; live exports are
  keyed by room version and engine revision.
- #8551: added Duplicate to the Word file menu, which made the copy path
  reachable.
- #9115: stored keys need an expiry; live files live under `temp_files/`,
  which the bucket expires after a day.

---
pr: 11217
title: "fix(drive): stop counting an opened email attachment as adopted"
date: 2026-11-18
area: "drive"
crates:
  - "documents"
paths:
  - ".sqlx/query-93f7ecb90fa4e297b3cca388efa1d9f184ac02ad5f2add5acdae1a7dfc8e2a07.json"
  - ".sqlx/query-e7bdf52d473ff81b5999d1d7b382247366304b56eeffbef3edcca6394400547c.json"
  - "crates/documents/AGENTS.md"
  - "crates/documents/src/outbound/pg_released_attachments.rs"
  - "crates/documents/src/outbound/pg_released_attachments/test.rs"
  - "docs/agent-guide/files.md"
severity: user-facing
source: backfilled
---

# fix(drive): stop counting an opened email attachment as adopted

[#11217](https://github.com/macro-inc/macro/pull/11217), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The released-attachment drain, and the orphan cleanup that previews it through the same `classify` query, keeps an email attachment whose mail is gone when its owner adopted it. One of the checks was "the document has a second version". The PDF viewer writes a version on the first open by anyone who can edit: the server has no modification-data snapshot for an imported PDF, so `useSaveModificationData` sees a hash mismatch and PUTs `/documents/{id}` with the PDF's own annotations as placeables (or none). It saves again when the view closes, because it never refreshes that snapshot. Opening an attachment once therefore kept it in My Files after its email was gone. On dev, most of the attachments the drain kept were kept by that check alone. Opening counts as viewing, not adopting.

## Fix

`classify` replaces "a second version" with three signals:

- **A version with content of its own**: a second version without a `DocumentInstanceModificationData` row (the import's own version is the first). An HTML attachment saved from the code view is one.
- **A placeable the user added, changed or removed in the PDF viewer**: any modification-data row of the document holds a placeable with `originalIndex = -1` (made in Macro: a text box or signature) or `wasEdited = true`, or two saves hold different numbers of placeables (one of the PDF's own annotations was removed).
- **An `edited` activity**: `edit_document` publishes `Updated` for every rename, move and sharing change, and the activity consumer records it as `edited`. That row is the only durable trace a rename leaves, so a renamed attachment is now kept. Moving back to the root and changing sharing also count.

Folder, grant, sharing-changed, highlight, placed-comment and comment-thread checks are unchanged. The PDF viewer is not changed: the drain's signal was what was wrong, and the viewer's save is how it persists annotations a PDF already has.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

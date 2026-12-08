---
pr: 7443
title: "fix(docx): open uploaded DOCX files again"
date: 2026-10-03
area: "docx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-write/definition.test.ts"
  - "apps/web/src/features/block-write/definition.ts"
  - "apps/web/src/lib/queries/storage/documentLoad/sync-document-context.test.ts"
  - "apps/web/src/lib/queries/storage/documentLoad/sync-document-context.ts"
severity: user-facing
source: enriched
---

# fix(docx): open uploaded DOCX files again

[#7443](https://github.com/macro-inc/macro/pull/7443), merged 2026-10-03.

## Symptom

Uploaded DOCX files returned Unable to load this document when opened.

## Root cause

The `write` block used `fetchSyncDocumentOpenContext`, which requires content already in the sync service. Uploaded DOCX files start as stored files with a presigned URL.

## Fix

Add `fetchFileDocumentOpenContext` and use it from the `write` block definition. Keep session-bound synchronization on the native path while allowing the web loader to open the stored file.

## How it was found

The PR body records reproducing the error in dev after the collaborative editor merged.

## Prevention

`definition.test.ts` and `sync-document-context.test.ts` exercise the file loader and native session-bound synchronization.

## Prior art

- [#7435](https://github.com/macro-inc/macro/pull/7435): introduced the collaborative DOCX load path that rejected uploaded files.

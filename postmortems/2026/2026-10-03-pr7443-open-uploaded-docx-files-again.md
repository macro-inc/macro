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
source: backfilled
---

# fix(docx): open uploaded DOCX files again

[#7443](https://github.com/macro-inc/macro/pull/7443), merged 2026-10-03.

## Symptom

Since the collaborative DOCX editor merged (macro-inc/macro#7435), every DOCX in dev opens to "Unable to load this document", with nothing in the console.

The last commit before that merge loaded the `write` block through `fetchSyncDocumentOpenContext`. That loader only accepts documents whose content already lives in the sync service, which today means Markdown (`resolve_markdown_sync_service_location`). An uploaded DOCX stays a stored file until someone with edit access first opens it and seeds it into the sync service. So its location is a presigned URL, and the loader returns `INVALID`. `DocumentBlockContainer` shows that as the generic retryable error.

The browser tests didn't catch it: they run the editor in a standalone harness that skips the app's block loader.

## Root cause

_not recorded_

## Fix

- Add `fetchFileDocumentOpenContext` to `sync-document-context.ts`. It reuses the session-bound loader that Markdown uses, with two differences:
  - its remote load skips the sync-service location check, because an uploaded file has none until it's seeded;
  - it never opens from the offline cache, because there's no local snapshot.
- The `write` block loads through `fetchFileDocumentOpenContext` and passes its `authorization` to the sync connection. As with Markdown on native, the connection closes when the signed-in identity changes, and writes are blocked when a fresh token grants less access.
- On web there is no document session, so DOCX connects with a plain token, exactly as Markdown does. Reconnects fetch a fresh permission token.
- The Markdown loader's order of fetching, checking the location and binding the token is unchanged.

## How it was found

_not recorded_

## Prevention

- `definition.test.ts`: the block loads through the file open context, never the Markdown one, and load errors pass through.
- `sync-document-context.test.ts`:
  - on web, the file context opens without fetching the location;
  - on native, it returns a session-bound authorization, never opens from cache, and invalidates on logout.
- `vitest` for `features/block-write` and `lib/queries/storage/documentLoad`: 92 tests pass. Biome and the ast-grep rules are clean.
- `tsc`: no new errors. The remaining errors come from private packages a local checkout can't install.
- DOCX collaboration browser suite, with the real sync service Worker and Chromium: two people editing live (typing, concurrent edits, bold, a comment, a paragraph split) converge.
- Not verified in the deployed app: no dev sign-in from the environment I worked in. After this deploys, open one DOCX with an editor first, then a second account, to confirm.

## Prior art

_not recorded_

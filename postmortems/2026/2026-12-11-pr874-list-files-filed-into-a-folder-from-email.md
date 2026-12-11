---
pr: 874
title: "fix(drive): list files filed into a folder from email"
date: 2026-12-11
area: "drive"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/drive.mdx"
  - "apps/web/src/features/drive-view/core/drive-filters.ts"
  - "apps/web/src/features/drive-view/queries/drive-data-source.test.ts"
  - "apps/web/src/features/drive-view/queries/drive-data-source.ts"
  - "apps/web/src/features/drive-view/queries/drive-query.test.ts"
  - "apps/web/src/features/drive-view/queries/drive-query.ts"
  - "apps/web/src/features/drive-view/queries/drive-search.test.ts"
  - "apps/web/src/features/drive-view/queries/drive-search.ts"
  - "apps/web/src/lib/queries/soup/graphql/first-page.goldens.json"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-11-pr874-list-files-filed-into-a-folder-from-email.md"
severity: user-facing
source: written
---

# fix(drive): list files filed into a folder from email

[#874](https://github.com/macro-inc/macro-internal/pull/874).

## Symptom

A Drive folder whose files had come from email showed "This folder is
empty", although the files were live, opened by link, and the folder's REST
contents listed them. Reloading did not help.

## Root cause

Drive's default Source scope keeps auto-saved email attachments out of a
list with `isEmailAttachment = false`, and `baseTrees` in `drive-query.ts`
ANDed that clause into a folder's document filter, as the folder's search
request and local-match scoping did. Soup reads the flag as "the document has
a `document_email` row", and filing an attachment into a folder keeps that
row, so a folder hid every file someone deliberately moved into it from
email. The list clause dates from Drive's first folder view; nothing recorded
that a folder is the place where a person has already chosen to keep a file.
The Dec 10 release carried the same default into the folder's search (document
search on the attachment flag, and local matches scoped by the cache's
attachment flag), so the folder's search hid those files too.

## Fix

One rule, `driveEmailAttachmentFilter`, now decides the attachment clause for
the Soup input, the search request and the local-match scoping: a folder
lists every file filed in it, its **Email attachments** scope still narrows
it to them, and the tabs (My Files, Recent, Shared with me) and their search
keep auto-saved attachments out as before. The folder's default first page
and input key now equal its All files page.

## How it was found

A user report of a folder that looked empty after its files were moved in
from email.

## Prevention

Unit tests over the folder's Soup input, its search request and its local
matches (`drive-query.test.ts`, `drive-search.test.ts`,
`drive-data-source.test.ts`) fail on the old clause, and the recorded first
pages pin the folder input.

## Prior art

- [#3776](https://github.com/macro-inc/macro/pull/3776): added
  `isEmailAttachment: false` to the Documents presets; the folder clause
  repeated the pattern without exempting filed files.
- [#10948](https://github.com/macro-inc/macro/pull/10948): made the email
  link the lasting marker of an attachment and keeps it on files their owner
  adopted (moved into a folder, shared, edited), the files this hid.
- [#4944](https://github.com/macro-inc/macro/pull/4944): the attachment flag
  depends on `document_email` links, which differ across ingestion paths.

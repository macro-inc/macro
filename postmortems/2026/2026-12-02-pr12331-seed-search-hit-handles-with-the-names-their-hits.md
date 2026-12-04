---
pr: 12331
title: "fix(sdk): seed search hit handles with the names their hits carry"
date: 2026-12-02
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/src/entities/chats/chat.ts"
  - "packages/sdk/src/entities/documents/document.ts"
  - "packages/sdk/src/entities/projects/project.ts"
  - "packages/sdk/src/entities/tasks/task.ts"
  - "packages/sdk/tests/seeded-search-hits.test.ts"
severity: user-facing
source: backfilled
---

# fix(sdk): seed search hit handles with the names their hits carry

[#12331](https://github.com/macro-inc/macro/pull/12331), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Unified search returns each hit's name, and for documents also the owner and file type. The search service fills these from Postgres when it answers. Even so, `documents.search`, `tasks.search`, `chats.search` and `projects.search` returned bare handles. A program that searched and then read `name()` therefore made one detail request per hit, one after another.

In one agent session today, three programs worked this way:
- One searched documents twice and chats once, read each hit's name, and timed out at the 30 s deadline after 20 document detail reads.
- The other two took 19.5 s (20 detail reads) and 14.0 s (12).

Across all users over the last 7 days, `documents.search(` appears in programs in 381 sessions, `tasks.search(` in 367 and `projects.search(` in 251. These are replica counts of the source text only.

## Fix

- `documents.search` and `tasks.search` seed `name`, `owner` and `fileType` from the hit (`searchHitDetail` in `src/entities/documents/document.ts`).
- `chats.search` and `projects.search` seed `name`. `channels.search` already seeds its type the same way.
- A field the hit doesn't carry still loads the detail. Seeds never serialize, and any write or load drops them (`withListed`, #11137).
- A canvas or spreadsheet found by search now links to its own editor from `webUrl()` without first loading its detail. The `webUrl()` doc says so.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/tests/seeded-search-hits.test.ts`

## Prior art

_not recorded_

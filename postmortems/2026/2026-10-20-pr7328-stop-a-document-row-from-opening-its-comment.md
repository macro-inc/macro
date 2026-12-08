---
pr: 7328
title: "fix(comments): stop a document row from opening its comment drawer on mobile"
date: 2026-10-20
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(comments): stop a document row from opening its comment drawer on mobile

[#7328](https://github.com/macro-inc/macro/pull/7328), merged 2026-10-20.

## Symptom

On a phone, opening a document from Home, Inbox, or Files could repeatedly cover it with the comment thread drawer.

## Root cause

`openEntityInSplitFromUnifiedList` targeted the row's latest non-done comment notification for document opens, even on touch where the comment opens as an overlay.

## Fix

`next-soup/utils.ts` skips the implicit comment target on touch. Opening the notification itself still targets the comment.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/utils.test.ts` adds a touch document-open case.

## Prior art

- [#6917](https://github.com/macro-inc/macro/pull/6917): kept the row's comment target alive until the notification was marked done.

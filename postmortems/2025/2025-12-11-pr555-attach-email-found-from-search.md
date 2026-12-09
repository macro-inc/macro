---
pr: 555
title: "fix(chat): Attach email found from search"
date: 2025-12-11
area: "chat"
crates: []
paths:
  - "js/app/packages/core/component/AI/signal/attachment.ts"
severity: user-facing
source: enriched
---

# fix(chat): Attach email found from search

[#555](https://github.com/macro-inc/macro/pull/555), merged 2025-12-11.

## Symptom

An email selected from search could fail to attach to a chat when it was absent from the email list.

## Root cause

`getEmailAttachment` in `attachment.ts` looked up the ID in `emails()` and returned early if the local list had no match.

## Fix

`mentionToAttachment` passes the full `ItemMention` for email and channel attachments. `getEmailAttachment` constructs the attachment from the mention's `itemId` and `documentName`, with `No Subject` as the fallback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

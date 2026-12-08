---
pr: 7069
title: "fix(web): derive agent senders for fetched discussion threads"
date: 2026-09-27
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/messages/document-messages.ts"
  - "apps/web/src/lib/queries/messages/message-sender.ts"
  - "apps/web/src/lib/queries/messages/sync.ts"
  - "apps/web/src/lib/queries/messages/tests/message-sender.test.ts"
  - "apps/web/src/lib/queries/messages/tests/sync.test.ts"
  - "apps/web/src/lib/queries/messages/thread-replies.ts"
  - "apps/web/src/lib/service-clients/service-storage/messages.ts"
severity: user-facing
source: enriched
---

# fix(web): derive agent senders for fetched discussion threads

[#7069](https://github.com/macro-inc/macro/pull/7069), merged 2026-09-27.

## Symptom

Live agent comments in document discussions could display as Bot with no attribution until refresh.

## Root cause

`loadDocumentRootState` wrote the raw thread response into a cache used by the discussion margin. Sender derivation ran for timeline messages but was absent from fetched thread roots and replies.

## Fix

Add `normalizeMessageThreadSenders` and use it in a shared `fetchMessageThread` for the live root loader, standalone thread query, and document threads. Augment the thread service type so the derived sender is available to rendering.

## How it was found

_not recorded_

## Prevention

Added thread sender and synchronization coverage in `queries/messages/tests/message-sender.test.ts` and `sync.test.ts`.

## Prior art

None found.

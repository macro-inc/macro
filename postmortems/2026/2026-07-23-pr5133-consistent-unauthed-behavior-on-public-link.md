---
pr: 5133
title: "fix: consistent unauthed behavior on public-link surfaces"
date: 2026-07-23
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-chat/definition.ts"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/lib/queries/channel/channel-messages.ts"
  - "apps/web/src/lib/queries/cognition/chat-data.ts"
  - "apps/web/src/lib/queries/properties/tags.ts"
severity: user-facing
source: backfilled
---

# fix: consistent unauthed behavior on public-link surfaces

[#5133](https://github.com/macro-inc/macro/pull/5133), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Anonymous viewers of an inaccessible chat now get the standard unauthorized view (with login prompt) instead of "an unexpected error has occurred" — the chat block load maps 401/404/410 through `loadResult` like every other block. Also audited the other public-link surfaces (pdf/code/canvas/image/video render fine anonymously): stops the tags query from firing for anonymous/unsettled sessions so the side panel deterministically shows "Tags unavailable", and makes the channel-messages retry respect the global no-retry-on-401/403 rule. Anonymous *view* of public chats additionally needs #5090 plus a `get_chat` fix (`get_authenticated_user` 403s anonymous receipts) — verified E2E with a locally patched DCS: public chat renders read-only for an anonymous viewer, authed owner unaffected.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

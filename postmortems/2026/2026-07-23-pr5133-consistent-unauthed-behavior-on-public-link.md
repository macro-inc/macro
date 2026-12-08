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
source: enriched
---

# fix: consistent unauthed behavior on public-link surfaces

[#5133](https://github.com/macro-inc/macro/pull/5133), merged 2026-07-23.

## Symptom

Anonymous viewers opening an inaccessible chat saw an unexpected error instead of the standard sign-in prompt.

## Root cause

The chat block in `block-chat/definition.ts` manually mapped service errors and bypassed the common `loadResult` mapping.

## Fix

Load chats through `fetchAndCacheChat` and `loadResult` to share error mapping and cached data. Gate tag queries on known authentication and stop message retries for unauthorized and forbidden responses.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5090](https://github.com/macro-inc/macro/pull/5090): Added anonymous viewing for publicly shared chats.
- [#5091](https://github.com/macro-inc/macro/pull/5091): Addressed tag query behavior for public-link viewers.

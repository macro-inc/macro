---
pr: 13047
title: "fix(channels): offer yourself when your name is typed after from:"
date: 2026-12-02
area: "channels"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/channels.mdx"
  - "apps/web/src/features/channel/Channel/channel-find-query.test.ts"
  - "apps/web/src/features/channel/Channel/channel-find-query.ts"
severity: user-facing
source: backfilled
---

# fix(channels): offer yourself when your name is typed after from:

[#13047](https://github.com/macro-inc/macro/pull/13047), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Find in a channel left you out of the people it offers after `from:`, because the `me` row offers you. That row shows only while the typed text starts "me", so typing your own name offered nobody, though the search finds your messages. You're now offered by name or address like any other member, as the Search view's people rows do, and left out only while `me` is on offer; the channels doc says so.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/channel-find-query.test.ts`

## Prior art

_not recorded_

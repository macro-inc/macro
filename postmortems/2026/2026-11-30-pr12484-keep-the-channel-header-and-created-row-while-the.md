---
pr: 12484
title: "fix(channels): keep the channel header and created row while the cache comes and goes"
date: 2026-11-30
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Message/tests/channel-created-indicator.test.tsx"
  - "apps/web/src/lib/core/context/channels.test.tsx"
  - "apps/web/src/lib/core/context/channels.ts"
  - "apps/web/src/lib/queries/channel/tests/filling-directory.ts"
severity: user-facing
source: enriched
---

# fix(channels): keep the channel header and created row while the cache comes and goes

[#12484](https://github.com/macro-inc/macro/pull/12484), merged 2026-11-30.

## Symptom

A GraphQL cache transition could briefly hide the channel header actions, channel creation row, and composer name.

## Root cause

`createAppChannelDirectory` switched to an empty directory during fallback or recovery. `useChannel` then returned pending until the replacement answered.

## Fix

`channels.ts` retains the last shown channel lookup across same-login directory transitions. Lookup state is scoped to the account session so it does not carry across sign-out or account changes.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/context/channels.test.tsx` checks lookup retention and account scope, and the channel creation indicator test covers the row.

## Prior art

None found.

---
pr: 13064
title: "fix(channels): offer only matching addresses for an address typed after from:"
date: 2026-12-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/channel-find-query.test.ts"
  - "apps/web/src/features/channel/Channel/channel-find-query.ts"
severity: user-facing
source: backfilled
---

# fix(channels): offer only matching addresses for an address typed after from:

[#13064](https://github.com/macro-inc/macro/pull/13064), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Find in a channel split an address typed after `from:` at the "@" when matching member names, so `from:gab@` also offered members whose addresses start "gabtest", not "gab@". Typed text holding an "@" now matches addresses only, as the Search view's people do.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/channel-find-query.test.ts`

## Prior art

_not recorded_

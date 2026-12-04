---
pr: 6778
title: "fix(channels): prevent consecutive message layout flash"
date: 2026-09-22
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/message-grouping-meta.ts"
  - "apps/web/src/features/channel/Channel/tests/message-grouping-meta.test.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): prevent consecutive message layout flash

[#6778](https://github.com/macro-inc/macro/pull/6778), merged 2026-09-22.

## Symptom

A consecutive channel message or thread reply could briefly show its own header and
avatar, then collapse into the previous message after acknowledgment.

## Root cause

`shouldGroupWithPreviousMessage` compared absent sender attribution directly, treating
optimistic `undefined` and confirmed `null` as different senders for grouping.

## Fix

`apps/web/src/features/channel/Channel/message-grouping-meta.ts` normalizes both absent
values to null before comparison. Distinct bot trigger users still get separate headers.

## How it was found

An isolated Chromium fixture reproduced a row-height jump before the fix.

## Prevention

`apps/web/src/features/channel/Channel/tests/message-grouping-meta.test.ts` tests both
orders of null and undefined attribution and keeps coverage for distinct bot
attribution.

## Prior art

None found.

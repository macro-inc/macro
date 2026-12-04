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
source: backfilled
---

# fix(channels): prevent consecutive message layout flash

[#6778](https://github.com/macro-inc/macro/pull/6778), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Normalize absent sender attribution so consecutive messages and thread replies render grouped immediately, without expanding and collapsing on acknowledgement. Preserve separate headers for bot messages triggered by different users.

Validation: 24 tests, TypeScript, and `just check` pass. An isolated Chromium fixture reproduced the layout jump before the fix and confirmed stable row heights afterward.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/message-grouping-meta.test.ts`

## Prior art

_not recorded_

---
pr: 5871
title: "fix(web): mark soup channel target notifications read"
date: 2026-08-24
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
severity: user-facing
source: enriched
---

# fix(web): mark soup channel target notifications read

[#5871](https://github.com/macro-inc/macro/pull/5871), merged 2026-08-24.

## Symptom

Opening a channel message from Soup could leave its notification unread.

## Root cause

The channel's message marker relied on the separately paginated global notification source. The Soup row could carry the notification edge even when that source omitted it.

## Fix

Invoke `markChannelTargetSeenOnOpen` from the Soup open paths. Match the attached unread notification to the targeted message so it can be marked read independently of the global page.

## How it was found

_not recorded_

## Prevention

Add tests in `features/next-soup/utils.test.ts` for marking an attached notification read and reporting a marking failure.

## Prior art

None found.

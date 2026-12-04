---
pr: 8276
title: "fix(channels): revalidate cached messages after reconnect"
date: 2026-10-19
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/lib/queries/messages/sync.ts"
  - "apps/web/src/lib/queries/messages/tests/revalidation.test.ts"
  - "apps/web/src/lib/queries/messages/tests/timeline.test.ts"
  - "apps/web/src/lib/queries/messages/timeline.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): revalidate cached messages after reconnect

[#8276](https://github.com/macro-inc/macro/pull/8276), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Cached channels could remain stale on iOS after reconnecting: a created-at delta only found new root messages, not replies, reactions, edits, or deletions on existing roots.

## Fix

- Revalidate cached channel timeline pages and thread previews after reconnecting or reopening.
- Preserve live updates and pending pagination when an in-flight fetch restarts.
- Handle detached restart failures through `fireAndForget`.
- Trace actual restarts with the opaque channel ID, query count, pagination directions, and sanitized settlement outcomes.
- Add regression coverage and update the channel debugging guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/messages/tests/revalidation.test.ts`
- `apps/web/src/lib/queries/messages/tests/timeline.test.ts`

## Prior art

_not recorded_

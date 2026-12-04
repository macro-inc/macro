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
source: enriched
---

# fix(channels): revalidate cached messages after reconnect

[#8276](https://github.com/macro-inc/macro/pull/8276), merged 2026-10-19.

## Symptom

After reconnecting on iOS, cached channel threads could miss replies, reactions, edits, or deletions.

## Root cause

The cached reopen path in `messages/timeline.ts` fetched a created-at delta, which only surfaced new root messages.

## Fix

The timeline revalidates cached pages and thread previews on reconnect or reopen. `messages/sync.ts` restarts stale in-flight fetches while preserving realtime changes and pending pagination.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/messages/tests/revalidation.test.ts` and `timeline.test.ts` cover cache revalidation and timeline behavior.

## Prior art

None found.

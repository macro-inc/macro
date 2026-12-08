---
pr: 12447
title: "fix(notifications): keep cleared rows hidden until the inbox is read again"
date: 2026-12-02
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/work-feed/primitives/work-feed.ts"
  - "apps/web/src/features/home/work-feed/queries/work-feed-query.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-clear.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-row.ts"
  - "apps/web/src/features/notifications-inbox/queries/inbox-clears.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-clear.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-live-changes.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-source.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-source.ts"
  - "apps/web/src/features/notifications-inbox/tests/inbox-source.ts"
  - "apps/web/src/lib/queries/attention-feed/live-attention-feed.test.ts"
  - "apps/web/src/lib/queries/attention-feed/live-attention-feed.ts"
  - "apps/web/src/lib/queries/attention-feed/tests/fake-client.ts"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notifications): keep cleared rows hidden until the inbox is read again

[#12447](https://github.com/macro-inc/macro/pull/12447), merged 2026-12-02.

## Symptom

After Clear all in Notifications, cleared rows could briefly return before disappearing again.

## Root cause

The completed clear stopped suppressing rows before a fresh inbox read arrived. Coalesced refetches and live page writes could also resolve or write back stale snapshots.

## Fix

The inbox retains its clear marks until a confirming read and coordinates page updates with refetch completion. Live changes use the shared page writer to avoid overwriting a newer page with stale rows.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/notifications-inbox/queries/notification-inbox-clear.test.ts` and `apps/web/src/lib/queries/attention-feed/live-attention-feed.test.ts` cover clear visibility and refresh ordering.

## Prior art

None found.

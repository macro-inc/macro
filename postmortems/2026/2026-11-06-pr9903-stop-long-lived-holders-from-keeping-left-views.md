---
pr: 9903
title: "fix(web): stop long-lived holders from keeping left views alive"
date: 2026-11-06
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/splitFocusTracker.ts"
  - "apps/web/src/features/block-channel/component/Top.tsx"
  - "apps/web/src/features/notifications-inbox/context/notifications-inbox-context.ts"
  - "apps/web/src/features/notifications-inbox/open-notification-in-split.ts"
  - "apps/web/src/features/notifications-inbox/primitives/describe-row.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-date-headers.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-list.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-selection.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-telemetry.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/row-actions.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/row-entity.ts"
  - "apps/web/src/features/notifications-inbox/queries/decode.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/decode.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-groups.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-source.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/src/lib/signals/focus.ts"
  - "apps/web/src/observability/flow.tsx"
severity: user-facing
source: enriched
---

# fix(web): stop long-lived holders from keeping left views alive

[#9903](https://github.com/macro-inc/macro/pull/9903), merged 2026-11-06.

## Symptom

Repeatedly visiting Notifications and opening previews retained views and DOM nodes after leaving.

## Root cause

Long-lived query, focus, title menu, and tracing objects retained view state or DOM. Notifications also mounted a separate editor for each card line.

## Fix

Release title menu refs on cleanup and use weak references for retained focus elements. Narrow tracing captures, reconcile notification rows by ID, and share a static markdown rendering context across card text.

## How it was found

QA observed elevated retained heap. Heap snapshots after repeated navigation and forced GC identified the retaining objects.

## Prevention

No new regression test added.

## Prior art

None found.

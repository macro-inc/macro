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
source: backfilled
---

# fix(web): stop long-lived holders from keeping left views alive

[#9903](https://github.com/macro-inc/macro/pull/9903), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

Going back and forth between the Notifications view and other views, after opening previews there, kept every visited view in memory. QA saw the heap stay about 140 MB high after leaving and forcing GC. Reproduced in a production-like build of main: from a 51.9 MB Home baseline, ten trips (Notifications with scrolling and previews, out through Email and Home) ended at 222.2 MB and 15.7k DOM nodes after forced GC, growing about 17 MB and 1,000 nodes per trip and never released.

With this change the same ten trips end at 99.6 MB and 6.8k nodes: after the second trip each adds about 1 MB and no DOM nodes, and over twenty trips that falls to about 0.2 MB a trip.

## Fix

Heap snapshots showed the views were kept by objects that outlive them, each holding the last thing a view touched:

```
urql operation context ─ trace parent ─ TraceFlow scope getter ─ (shared closure) ─ props ─ whole view
split panel            ─ last pointerdown target ─────────────────────────────────────── whole view
split focus tracker    ─ last focused child per split ────────────────────────────────── whole view
global focus listener  ─ last FocusEvent (stored as the signal value) ─ target ─────────── whole view
split title            ─ file menu mount set by a view's label, never cleared ─ portal ─── whole view
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications-inbox/primitives/describe-row.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/inbox-date-headers.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/inbox-list.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/inbox-selection.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/inbox-telemetry.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/row-actions.test.ts`
- `apps/web/src/features/notifications-inbox/queries/decode.test.ts`
- `apps/web/src/features/notifications-inbox/queries/notification-inbox-groups.test.ts`

## Prior art

_not recorded_

---
pr: 12859
title: "fix(mark-done): show a run of dones as one \"Marked as done\" notice"
date: 2026-12-02
area: "mark-done"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/home.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/entity/extractors-notification/notification-actions.test.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-actions.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/actions/marked-done-notice.test.tsx"
  - "apps/web/src/features/next-soup/actions/marked-done-notice.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-notices.test.tsx"
  - "apps/web/src/features/notifications-inbox/views/inbox-notices.ts"
  - "apps/web/src/features/ui-gallery/toast-inventory.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.test.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
  - "docs/agent-guide/home.md"
severity: user-facing
source: backfilled
---

# fix(mark-done): show a run of dones as one "Marked as done" notice

[#12859](https://github.com/macro-inc/macro/pull/12859), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Marking several items done in a row opened one "Marked as done" notice per done, each with its own Undo and close button. The toast region shows the three oldest notices and queues the rest. So a quick run of dones stacked three identical notices whose Undo buttons belonged to the oldest items, while the newest item's notice waited unseen. Closing one let the next queued notice slide in at once, so the close button looked like it did nothing.

## Fix

Every mark-done notice goes through `createMarkedDoneNotice` (`next-soup/actions/marked-done-notice.ts`). The app keeps one open done notice. Each done changes it in place through the toast's existing `replace` option, which also restarts its 3-second timer. Each done still has its own entry on the undo stack:

```
done A ──▶ [ ✓ Marked as done · Undo(A) · × ]
done B ──▶ [ ✓ Marked as done · Undo(B) · × ]   same notice, changed in place, timer restarts
Cmd+Z  ──▶ undoes B, the notice closes
Cmd+Z  ──▶ undoes A
```

A done can take the notice down (its Undo, a failed write, a disposed entry) only while the notice still shows that done. Undoing an earlier done therefore leaves the latest done's notice up.

A toast changed in place keeps its place in the region. So if another toast opened after the notice (a partial-done alert, a failure, the inbox's Cleared notice), changing the notice would change a card that toast covers. The notice changes in place only while it is still the newest toast in its region (`toast.isNewest`). Otherwise it closes and the done opens a fresh notice in front.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/extractors-notification/notification-actions.test.tsx`
- `apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx`
- `apps/web/src/features/next-soup/actions/marked-done-notice.test.tsx`
- `apps/web/src/features/notifications-inbox/views/inbox-notices.test.tsx`
- `apps/web/src/lib/core/component/Toast/Toast.test.tsx`

## Prior art

_not recorded_

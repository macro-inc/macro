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
source: enriched
---

# fix(mark-done): show a run of dones as one "Marked as done" notice

[#12859](https://github.com/macro-inc/macro/pull/12859), merged 2026-12-02.

## Symptom

Marking several items done stacked identical notices, leaving the newest Undo queued behind older notices.

## Root cause

Each mark-done action opened a separate toast, and the region displayed its three oldest entries first.

## Fix

Reuse the newest open notice through `createMarkedDoneNotice` and the toast replacement option. Update its timer and Undo to the latest item while retaining individual history entries.

## How it was found

_not recorded_

## Prevention

`marked-done-notice.test.tsx`, `inbox-notices.test.tsx`, and `Toast.test.tsx` cover shared notice replacement and ordering.

## Prior art

None found.

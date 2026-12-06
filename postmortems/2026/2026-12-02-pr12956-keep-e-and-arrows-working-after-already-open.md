---
pr: 12956
title: "fix(notifications): keep e and arrows working after \"already open\""
date: 2026-12-02
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.focus.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/project-preview.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notifications): keep e and arrows working after "already open"

[#12956](https://github.com/macro-inc/macro/pull/12956), merged 2026-12-02.

## Symptom

In desktop Notifications, E and arrow keys could stop working after the preview reached an item already open in another split.

## Root cause

The preview selection guard activated the other split while leaving DOM focus in the Notifications list, whose shortcuts require an active split.

## Fix

Add the `keepActive` yield option and use it for selection-following previews in the Notifications view. Explicit opens can still activate the existing split.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/createPreviewSelectionGuard.focus.test.tsx` and the Notifications `project-preview.browser.e2e.ts` cover the active split behavior.

## Prior art

- [#12717](https://github.com/macro-inc/macro/pull/12717): It changed how the preview yields to an already-open split.

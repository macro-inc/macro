---
pr: 8708
title: "fix(mobile): fit the calendar file drawer and the task composer footer on phones"
date: 2026-10-24
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/EntityComposer.test.tsx"
  - "apps/web/src/components/ui/components/EntityComposer.tsx"
  - "apps/web/src/features/block-md/component/ComposeTask.tsx"
  - "apps/web/src/features/email-message/components/calendar-file-preview.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(mobile): fit the calendar file drawer and the task composer footer on phones

[#8708](https://github.com/macro-inc/macro/pull/8708), merged 2026-10-24.

## Symptom

At phone widths, the calendar attachment drawer and the task composer's Create Task button extended past the right edge.

## Root cause

`CalendarFilePreview` overrode the shared drawer width cap with `max-w-full`. The task footer placed all controls in a single row.

## Fix

`calendar-file-preview.tsx` uses the shared inset-aware width cap. `ComposeTask.tsx` lets the footer wrap, and `EntityComposer.tsx` hides the submit shortcut hint on touch.

## How it was found

Viewport measurements on a 390-pixel phone showed both controls extending beyond the screen.

## Prevention

`apps/web/src/components/ui/components/EntityComposer.test.tsx` covers the submit shortcut hint.

## Prior art

- [#8650](https://github.com/macro-inc/macro/pull/8650): Introduced the calendar attachment drawer.

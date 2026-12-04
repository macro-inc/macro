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
source: backfilled
---

# fix(mobile): fit the calendar file drawer and the task composer footer on phones

[#8708](https://github.com/macro-inc/macro/pull/8708), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

On a 390px phone, two sheets ran past the right edge of the screen (dev, October 23–24):

- The calendar attachment drawer from #8650 spanned x 8 to 398.
- The task composer's Create Task button spanned x 280 to 428.

## Fix

- `calendar-file-preview.tsx`: the dialog's class drops `max-w-full`. It replaced the drawer's own `max-w-[calc(100vw-16px)]`, so the 560px (`w-140`) sheet pinned at the drawer's 8px inset was capped at the whole viewport width instead of the inset. The shared Dialog already caps the width at `100vw - 16px` on phones (drawer) and on desktop. The drawer now spans x 8 to 382 at 390px and x 8 to 352 at 360px. On desktop the dialog is still 560px wide.
- The task composer's footer wraps (`flex-wrap`), as `ActionDialogShell.Footer` and the email reminder form's touch footer already do. Share with &lt;team&gt;, Create More and Create Task need about 400px on one row. On a phone, Share with &lt;team&gt; now keeps the left corner, and Create More and Create Task move to a right-aligned row below it. Create Task ends at x 366 at 390px and at x 336 at 360px, inside the sheet's 16px padding. Desktop stays on one row. The wrap is set on this one footer, not on the `EntityComposer.Footer` primitive: the company and folder composers' footers put truncating hint text next to Submit, and a wrapping primitive would move Submit to its own row on phones instead of truncating the hint.
- `EntityComposer.Submit` drops its ⌘↵ / Ctrl↵ hint on touch devices. There is no keyboard on a phone, and the reminder form's footer already leaves the hint off on touch. Desktop keeps the hint.
- `EntityComposer.test.tsx` covers the hint with and without touch. `docs/agent-guide/tasks.md` describes the phone footer.

Precedent: the 8px drawer inset that every MobileDrawer uses, and the wrapping footers of `ActionDialogShell` and the email reminder form.

Removing the hint also shortens Submit in the other `EntityComposer` footers on touch (CRM, routines, folders, documents). Their layout does not otherwise change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/ui/components/EntityComposer.test.tsx`

## Prior art

_not recorded_

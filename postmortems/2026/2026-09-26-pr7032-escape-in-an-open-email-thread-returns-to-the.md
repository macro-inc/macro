---
pr: 7032
title: "fix(email): Escape in an open email thread returns to the breadcrumb list"
date: 2026-09-26
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(email): Escape in an open email thread returns to the breadcrumb list

[#7032](https://github.com/macro-inc/macro/pull/7032), merged 2026-09-26.

## Symptom

Pressing Escape in an open email thread did nothing when no reply, expanded body or focused message could be dismissed.

## Root cause

The hotkey in `EmailDetailView.tsx` only invoked `handlers.cancel`, which returns false when there is no internal thread state to unwind.

## Fix

Call `closeThread` when `handlers.cancel` leaves Escape unhandled. The fallback follows the breadcrumb to the originating list and retains the existing unwind order.

## How it was found

_not recorded_

## Prevention

Document the Escape behavior in `docs/AGENT_GUIDE/surfaces.md`.

## Prior art

None found.

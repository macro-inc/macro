---
pr: 9899
title: "fix(email): wrap long invitation descriptions and align the guest row"
date: 2026-11-05
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-message/browser-test/invitation.browser.e2e.ts"
  - "apps/web/src/features/email-message/browser-test/invitation.html"
  - "apps/web/src/features/email-message/browser-test/invitation.tsx"
  - "apps/web/src/features/email-message/browser-test/playwright.config.ts"
  - "apps/web/src/features/email-message/browser-test/vite.config.ts"
  - "apps/web/src/features/email-message/components/calendar-invite-card.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(email): wrap long invitation descriptions and align the guest row

[#9899](https://github.com/macro-inc/macro/pull/9899), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

In a narrow pane, an email invitation card ("Updated invitation from …")
let a description with a long unbroken run (Google's Meet separator,
long links, forwarded mail) run past the card's edge, where it was
clipped with no way to scroll. The guest row's names also sat lower than
their icon.

Macro task: https://macro.com/app/task/01a1ac7f-d2b9-7618-b0e3-208c85a5c1c7

## Fix

Each wrapping element carried both `break-words` and
`[overflow-wrap:anywhere]`. Tailwind emits `break-words` later, so
`overflow-wrap: break-word` won. That value does not shrink min-content,
and the description is a flex item in an `items-start` column, so its
width grew to its longest token. `anywhere` lets min-content shrink, so
the text wraps at the card's width.

The `+N more` guest button kept the md control's `min-h-8` (and
`touch:min-h-9`), which made the guest line taller than the icon and
pushed the names down.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-message/browser-test/invitation.browser.e2e.ts`
- `apps/web/src/features/email-message/browser-test/invitation.html`
- `apps/web/src/features/email-message/browser-test/invitation.tsx`
- `apps/web/src/features/email-message/browser-test/playwright.config.ts`
- `apps/web/src/features/email-message/browser-test/vite.config.ts`

## Prior art

_not recorded_

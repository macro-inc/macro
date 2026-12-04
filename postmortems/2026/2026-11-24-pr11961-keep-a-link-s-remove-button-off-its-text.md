---
pr: 11961
title: "fix(properties): keep a link's remove button off its text"
date: 2026-11-24
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/property/editors/inline/InlineLinkEditor.tsx"
  - "apps/web/src/features/property/editors/inline/browser-test/inline-focus.browser.e2e.ts"
  - "apps/web/src/features/property/editors/inline/browser-test/inline-focus.tsx"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
severity: user-facing
source: backfilled
---

# fix(properties): keep a link's remove button off its text

[#11961](https://github.com/macro-inc/macro/pull/11961), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Hovering a Link property's value drew its remove × over the end of the link title behind a fade to the `hover` color, which is translucent in dark mode, so the title showed through. The × now takes its own space after the title, which truncates before it (the same split the entity chips use on touch); desktop shows it on hover or keyboard focus and touch always shows it, so it is no longer hover-only there. It also gets an accessible name ("Remove link", translated), stays enabled during the save so a keyboard remove keeps focus, and hands focus to the add button once the link is gone. The trade-off is that an editable link chip always reserves the ×'s 20px on desktop, rather than overlaying the title the way entity chips do on an opaque fill, because the link chip has no opaque background to overlay with.

The inline editor browser fixture (`editors/inline/browser-test`) does not load on main: it stops at `Cannot access 'PropertyEditor' before initialization`, a circular import through the property barrels, and the sibling `property/browser-test` fixture fails the same way. CI doesn't run either suite. The new Playwright cases (the title ends before the × on desktop hover and on touch) are added there but could not run. The same checks were made in a real browser instead, on a local stack with this change, in dark and light mode, at desktop width and at 390px with touch.

Dark and light desktop on hover, keyboard focus on the ×, and touch at 390px:

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editors/inline/browser-test/inline-focus.browser.e2e.ts`
- `apps/web/src/features/property/editors/inline/browser-test/inline-focus.tsx`

## Prior art

_not recorded_

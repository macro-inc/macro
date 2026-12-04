---
pr: 8839
title: "fix(mobile): let a tap inside a stacked sheet press its controls"
date: 2026-10-26
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/browser-test/fixture.tsx"
  - "apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts"
severity: user-facing
source: enriched
---

# fix(mobile): let a tap inside a stacked sheet press its controls

[#8839](https://github.com/macro-inc/macro/pull/8839), merged 2026-10-26.

## Symptom

Tapping Delete in a mobile confirmation above a calendar event sheet did nothing.

## Root cause

The underlying `MobileDrawer` installed a click guard on an outside pointer event even when its owner kept the drawer open. That guard swallowed the top sheet's click.

## Fix

Wait for the drawer's actual closed state before swallowing the rest of the tap. A top sheet remains interactive while the underlying drawer stays open.

## How it was found

_not recorded_

## Prevention

`mobile/browser-test/stacked-sheets.browser.e2e.ts` exercises controls on stacked guest, RSVP, and delete sheets.

## Prior art

- [#8709](https://github.com/macro-inc/macro/pull/8709): Introduced the outside-tap guard to prevent click-through after dismissal.

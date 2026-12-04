---
pr: 8670
title: "fix(mobile): dim the sheet beneath a stacked phone sheet"
date: 2026-10-23
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(mobile): dim the sheet beneath a stacked phone sheet

[#8670](https://github.com/macro-inc/macro/pull/8670), merged 2026-10-23.

## Symptom

Opening a second phone sheet over Event Details left the lower sheet's handle and buttons bright, and some underlying controls could remain active.

## Root cause

The `MobileDrawer` scrim was below every sheet, so a nested drawer's scrim dimmed the page but sat beneath the previous drawer.

## Fix

Put the scrim on the same layer as drawer content in `MobileDrawer.tsx`. The newer portal's scrim then sits above the previous sheet and below its own content.

## How it was found

_not recorded_

## Prevention

Document the stacked sheet invariant in `.agents/rules/web/mobile.md`.

## Prior art

None found.

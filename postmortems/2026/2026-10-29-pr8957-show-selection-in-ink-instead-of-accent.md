---
pr: 8957
title: "fix(mobile): show selection in ink instead of accent"
date: 2026-10-29
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/components/app/mobile/MobileDockButton.tsx"
  - "apps/web/src/components/app/mobile/MobileDockRow.tsx"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/PillTabs.tsx"
  - "apps/web/src/components/view-shell/MobileFilterDrawer.tsx"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(mobile): show selection in ink instead of accent

[#8957](https://github.com/macro-inc/macro/pull/8957), merged 2026-10-29.

## Symptom

The selected mobile dock destination and tabs used the workspace accent, making them look like links.

## Root cause

Mobile selection styling used accent, while the dock already applied full ink to every button.

## Fix

Use full ink for selected dock and drawer items and dim siblings. Update `PillTabs.tsx` and the mobile filters to use an ink selection background and document the convention in `.agents/rules/web/mobile.md`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

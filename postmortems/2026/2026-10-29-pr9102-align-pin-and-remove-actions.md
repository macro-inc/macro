---
pr: 9102
title: "fix(properties): align pin and remove actions"
date: 2026-10-29
area: "properties"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/src/components/ui/components/Button.docs.tsx"
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/features/property/core/Root.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
severity: user-facing
source: enriched
---

# fix(properties): align pin and remove actions

[#9102](https://github.com/macro-inc/macro/pull/9102), merged 2026-10-29.

## Symptom

Pin, add-value, and remove controls in the property side panel had inconsistent sizing and emphasis.

## Root cause

The side-panel row actions used different visual treatments, and the editor focus query could select a row action.

## Fix

The side panel aligns pin and add-value controls and uses the new `danger-ghost` Button variant for removal. `property/core/Root.tsx` skips row actions when restoring focus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

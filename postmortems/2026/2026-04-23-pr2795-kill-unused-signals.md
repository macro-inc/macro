---
pr: 2795
title: "fix(theme): kill unused signals"
date: 2026-04-23
area: "theme"
crates: []
paths:
  - "js/app/packages/block-email/component/compose/Compose.tsx"
  - "js/app/packages/block-theme/signals/themeSignals.ts"
  - "js/app/packages/core/component/ClippedPanel.tsx"
  - "js/app/packages/core/component/DocumentPreview.tsx"
  - "js/app/packages/core/component/UserTooltip.tsx"
  - "js/app/packages/core/signal/beveledCorners.ts"
severity: user-facing
source: enriched
---

# fix(theme): kill unused signals

[#2795](https://github.com/macro-inc/macro/pull/2795), merged 2026-04-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removed the beveled-corner, black-bezel, and gutter-size signals from the theme code. The email composer uses the default `ClippedPanel` wrapper, and affected preview and tooltip components drop their beveled-corner dependency.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

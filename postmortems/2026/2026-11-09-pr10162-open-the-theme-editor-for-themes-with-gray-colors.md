---
pr: 10162
title: "fix(settings): open the theme editor for themes with gray colors"
date: 2026-11-09
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Appearance.test.tsx"
  - "apps/web/src/features/theme/components/ColorPickerPopover.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(settings): open the theme editor for themes with gray colors

[#10162](https://github.com/macro-inc/macro/pull/10162), merged 2026-11-09.

## Symptom

The Edit theme action in Appearance could do nothing when a color picker failed to mount with a chroma parsing error.

## Root cause

Gray hex colors converted to near-zero OKLCH chroma that serialized in exponent notation, which the color library's string constructor rejected.

## Fix

Construct the picker color from lightness, chroma, hue and alpha coordinates in `ColorPickerPopover.tsx`. The picker no longer reparses the CSS string on mount.

## How it was found

Error tracking recorded the chroma exception across multiple users.

## Prevention

Add coverage for opening both default themes in `apps/web/src/features/settings/Appearance.test.tsx`.

## Prior art

- [#8526](https://github.com/macro-inc/macro/pull/8526): Changed the default theme surfaces to the hex grays that exposed the parser issue.

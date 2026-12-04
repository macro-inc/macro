---
pr: 4112
title: "fix(style): update theme mention chip style"
date: 2026-06-16
area: "style"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/ThemeMention.tsx"
  - "js/app/packages/theme/components/ThemeChips.tsx"
severity: user-facing
source: enriched
---

# fix(style): update theme mention chip style

[#4112](https://github.com/macro-inc/macro/pull/4112), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

`ThemeMention` duplicated custom color-chip rendering for theme tokens.

## Fix

Render the shared `ThemeChips` component from `ThemeMention.tsx` when a theme resolves. Update the mention badge styling and remove the local color formatting.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1307](https://github.com/macro-inc/macro/pull/1307): introduced theme mentions.

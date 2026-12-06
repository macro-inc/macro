---
pr: 4864
title: "fix(themes): when theme mention is clicked, apply it correctly"
date: 2026-07-15
area: "themes"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ThemeMention.tsx"
severity: user-facing
source: enriched
---

# fix(themes): when theme mention is clicked, apply it correctly

[#4864](https://github.com/macro-inc/macro/pull/4864), merged 2026-07-15.

## Symptom

Clicking a theme mention could fail to apply the referenced theme.

## Root cause

The click handler in `ThemeMention.tsx` passed only the mentioned theme ID to `applyTheme`.

## Fix

Pass the theme object to `pinTheme` in `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ThemeMention.tsx`. The handler now uses the pinning path for the referenced theme.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

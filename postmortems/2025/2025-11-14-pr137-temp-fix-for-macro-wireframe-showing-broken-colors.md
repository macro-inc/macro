---
pr: 137
title: "fix(login): temp fix for macro wireframe showing broken colors"
date: 2025-11-14
area: "login"
crates: []
paths:
  - "js/app/packages/app/component/auth/ThreeWireframe.tsx"
  - "js/app/packages/app/component/auth/store.ts"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-theme/signals/themeReactive.ts"
severity: user-facing
source: enriched
---

# fix(login): temp fix for macro wireframe showing broken colors

[#137](https://github.com/macro-inc/macro/pull/137), merged 2025-11-14.

## Symptom

The sign-in wireframe displayed broken colors.

## Root cause

The wireframe color store in `js/app/packages/app/component/auth/store.ts` read the old accent, surface, and contrast CSS properties from the body.

## Fix

Read the reactive `a0`, `b0`, and `c0` color components in `store.ts`. In `ThreeWireframe.tsx`, subscribe `setColor` through `createThemeEffect` so the renderer updates with the theme.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

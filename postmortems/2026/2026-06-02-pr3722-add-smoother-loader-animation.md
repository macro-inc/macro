---
pr: 3722
title: "fix(loader): add smoother loader animation"
date: 2026-06-02
area: "loader"
crates: []
paths:
  - "js/app/packages/core/component/LoadingSpinner.tsx"
  - "js/app/packages/icon/macro-brand-loader-2.svg"
severity: user-facing
source: enriched
---

# fix(loader): add smoother loader animation

[#3722](https://github.com/macro-inc/macro/pull/3722), merged 2026-06-02.

## Symptom

The loading spinner's animation needed smoother motion.

## Root cause

The loading component composited an animated noise grid with a separately overlaid logo.

## Fix

`js/app/packages/core/component/LoadingSpinner.tsx` replaces the composition with
`MacroBrandLoader`. The shared loader renders inside the existing 48-unit box with
padding.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

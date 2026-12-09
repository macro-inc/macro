---
pr: 4739
title: "fix(home): mobile top padding in home content layout"
date: 2026-07-12
area: "home"
crates:
  - "web"
paths:
  - "apps/web/packages/app/component/home/home.tsx"
severity: user-facing
source: enriched
---

# fix(home): mobile top padding in home content layout

[#4739](https://github.com/macro-inc/macro/pull/4739), merged 2026-07-12.

## Symptom

The mobile home layout did not account for the top content inset.

## Root cause

`HomeContent` used the default fixed top padding on mobile.

## Fix

Set mobile top padding in `home.tsx` to the top content inset plus half a rem. The layout can now account for the mobile chrome above the content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

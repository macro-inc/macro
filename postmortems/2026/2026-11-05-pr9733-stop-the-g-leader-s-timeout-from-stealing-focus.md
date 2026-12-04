---
pr: 9733
title: "fix(hotkeys): stop the g leader's timeout from stealing focus"
date: 2026-11-05
area: "hotkeys"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/go-to-leader.test.tsx"
  - "apps/web/src/components/app/app-sidebar/go-to-leader.ts"
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/sidebar-next/list-nav.test.tsx"
  - "apps/web/src/components/app/sidebar-next/list-nav.tsx"
severity: user-facing
source: enriched
---

# fix(hotkeys): stop the g leader's timeout from stealing focus

[#9733](https://github.com/macro-inc/macro/pull/9733), merged 2026-11-05.

## Symptom

Typing quickly after a G navigation shortcut could blur the destination composer and trigger global hotkeys instead.

## Root cause

The two-second leader reset remained armed when the destination fired before the 200 ms hint delay. Leaving the scope on timeout then focused the split.

## Fix

`go-to-leader.ts` owns the timers and cancels both when a destination fires. A completed shortcut cannot later run the reset that would steal focus.

## How it was found

The reproduction used a fast G then A and typing in the Agents composer before the reset fired.

## Prevention

`apps/web/src/components/app/app-sidebar/go-to-leader.test.tsx` and `apps/web/src/components/app/sidebar-next/list-nav.test.tsx` cover leader and navigation behavior.

## Prior art

None found.

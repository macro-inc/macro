---
pr: 11343
title: "fix(menus): list each title-menu tool once in the touch drawer"
date: 2026-11-18
area: "menus"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.test.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
severity: user-facing
source: enriched
---

# fix(menus): list each title-menu tool once in the touch drawer

[#11343](https://github.com/macro-inc/macro/pull/11343), merged 2026-11-18.

## Symptom

A channel's touch title menu could show Rename multiple times in place of Set and Remove Channel Picture. All duplicate rows ran Rename.

## Root cause

`SplitFileMenu` computed a key using `indexOf` against a JSX prop array that Solid rebuilt on each read. The lookup failed and every tool got the same key.

## Fix

`SplitFileMenu.tsx` indexes tools before applying their visibility filters. Each action keeps a distinct key even when an earlier tool is hidden.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/components/SplitFileMenu.test.tsx` checks each action appears once on touch and desktop and that the picture row invokes its own handler.

## Prior art

- [#10561](https://github.com/macro-inc/macro/pull/10561): Introduced the tool row's identity lookup.

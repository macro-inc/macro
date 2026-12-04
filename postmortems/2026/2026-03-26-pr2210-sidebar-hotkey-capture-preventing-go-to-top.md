---
pr: 2210
title: "fix(sidebar): sidebar hotkey capture preventing \"go to top\" hotkey for soup from firing"
date: 2026-03-26
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): sidebar hotkey capture preventing "go to top" hotkey for soup from firing

[#2210](https://github.com/macro-inc/macro/pull/2210), merged 2026-03-26.

## Symptom

Soup's go-to-top shortcut could fail after pressing the same leader key used for sidebar navigation.

## Root cause

The sidebar's `registerSidebarHotkeys` activated its key capture immediately on the leader key, before other leader sequences could run.

## Fix

Delay showing and activating the sidebar shortcuts by 200 ms. Clear that pending activation when a hotkey fires before the sidebar shortcuts become visible.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

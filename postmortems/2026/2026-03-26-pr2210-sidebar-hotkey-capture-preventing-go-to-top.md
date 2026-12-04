---
pr: 2210
title: "fix(sidebar): sidebar hotkey capture preventing \"go to top\" hotkey for soup from firing"
date: 2026-03-26
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: backfilled
---

# fix(sidebar): sidebar hotkey capture preventing "go to top" hotkey for soup from firing

[#2210](https://github.com/macro-inc/macro/pull/2210), merged 2026-03-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes an issue where other hotkey combos that are prefixed with the `GO_TO_LEADER_KEY`, like the soup's "go to top" hotkey, were not being fired because the sidebar was intercepting and capturing all keys after the first leader key press. 

While this was technically correct behavior (to avoid firing single hotkeys like "m" after the leader key was pressed), it didn't allow other leader key combos to work. To fix this, we add a delay to the sidebar hotkey capture so that other leader key combos can fire first before the sidebar starts taking precedence.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

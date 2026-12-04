---
pr: 3848
title: "fix(ios): callkit compiles correctly"
date: 2026-06-08
area: "ios"
crates: []
paths:
  - "js/app/tauri/callkit_plugin/ios/Sources/CallKitPlugin.swift"
severity: user-facing
source: enriched
---

# fix(ios): callkit compiles correctly

[#3848](https://github.com/macro-inc/macro/pull/3848), merged 2026-06-08.

## Symptom

The iOS CallKit plugin failed to compile with its initializer at the previous
visibility.

## Root cause

`initPlugin` in `CallKitPlugin.swift` had default Swift visibility.

## Fix

`js/app/tauri/callkit_plugin/ios/Sources/CallKitPlugin.swift` declares `initPlugin()`
public. That exposes the plugin entry point to its caller.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

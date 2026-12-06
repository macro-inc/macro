---
pr: 10259
title: "fix(ios): keep the app visible in the app switcher"
date: 2026-11-17
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/ios-releases.md"
  - "apps/web/src/lib/tauri/push-api.ts"
  - "apps/web/tauri/ios_push_plugin/AGENTS.md"
  - "apps/web/tauri/ios_push_plugin/ios/Sources/NotificationsPlugin.swift"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(ios): keep the app visible in the app switcher

[#10259](https://github.com/macro-inc/macro/pull/10259), merged 2026-11-17.

## Symptom

The iOS app went blank in the app switcher or under system overlays. Tapping a banner over the active app could also blank it.

## Root cause

The iOS push plugin covered the WebView whenever the app resigned active state, regardless of whether a notification tap was pending.

## Fix

The plugin reserves the cover for a pending tap during background or startup navigation. An active app applies a banner tap in place without covering the WebView.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8337](https://github.com/macro-inc/macro/pull/8337): added the native cover for notification launch handoff.

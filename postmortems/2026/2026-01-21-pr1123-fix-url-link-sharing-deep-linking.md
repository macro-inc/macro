---
pr: 1123
title: "fix(mobile): fix url link sharing + deep linking"
date: 2026-01-21
area: "mobile"
crates: []
paths:
  - "js/app/packages/core/util/url.ts"
  - "js/app/tauri/navigation_plugin/src/scheme.rs"
  - "js/app/tauri/navigation_plugin/src/tests.rs"
  - "js/app/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(mobile): fix url link sharing + deep linking

[#1123](https://github.com/macro-inc/macro/pull/1123), merged 2026-01-21.

## Symptom

Links shared from the desktop app could use the wrong origin, and native deep-link handling could reject web URLs.

## Root cause

`core/util/url.ts` used the current origin for share URLs. The native deep-link handler passed every URL to the custom-scheme constructor, while mobile routes expected paths without the web app prefix.

## Fix

The URL helper selects the appropriate web origin in Tauri. The native handler distinguishes custom-scheme from HTTP and HTTPS URLs, and `MacroScheme::from_url` normalizes the web path while preserving its query.

## How it was found

_not recorded_

## Prevention

`js/app/tauri/navigation_plugin/src/tests.rs` checks universal-link path extraction, query preservation, and nested paths.

## Prior art

None found.

---
pr: 1769
title: "fix[mobile]: channel message links"
date: 2026-03-04
area: "unknown"
crates: []
paths:
  - "js/app/packages/channel/Channel/create-channel-message-actions.ts"
  - "js/app/packages/core/util/url.ts"
  - "js/app/packages/core/util/webOrigin.ts"
severity: user-facing
source: enriched
---

# fix[mobile]: channel message links

[#1769](https://github.com/macro-inc/macro/pull/1769), merged 2026-03-04.

## Symptom

A channel message link copied in native mobile could contain the native origin instead of the web origin.

## Root cause

`create-channel-message-actions.ts` used `window.location.href` as the link base.

## Fix

The link builder now combines `getWebOrigin()` with the current path, query, and hash. `webOrigin.ts` provides the same Tauri-aware origin logic for channel sharing and the general URL helper.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1123](https://github.com/macro-inc/macro/pull/1123): Addressed web links and deep linking on native mobile.

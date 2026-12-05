---
pr: 5291
title: "fix(ios): clicking links"
date: 2026-07-29
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/url.ts"
severity: user-facing
source: enriched
---

# fix(ios): clicking links

[#5291](https://github.com/macro-inc/macro/pull/5291), merged 2026-07-29.

## Symptom

External links could fail to open from the native app.

## Root cause

The external URL helper used browser window behavior without routing through the native navigation plugin.

## Fix

`openExternalUrl` in `apps/web/src/lib/core/util/url.ts` uses same-window navigation in Tauri. The native plugin intercepts it and opens the destination in the system browser.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5049](https://github.com/macro-inc/macro/pull/5049): Earlier work on the same external URL handling.

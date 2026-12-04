---
pr: 10728
title: "fix(desktop): open external links through a native command"
date: 2026-11-13
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/native-commands.json"
  - "apps/web/src/lib/core/util/url.test.ts"
  - "apps/web/src/lib/core/util/url.ts"
  - "apps/web/tauri/navigation_plugin/src/lib.rs"
  - "apps/web/tauri/navigation_plugin/src/tests.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(desktop): open external links through a native command

[#10728](https://github.com/macro-inc/macro/pull/10728), merged 2026-11-13.

## Symptom

On Linux desktop, an external link opened after awaiting a request could do nothing.

## Root cause

WebKitGTK required a live user gesture for the popup request used by `openExternalUrl`.

## Fix

The desktop URL helper invokes `open_external_url` for absolute URLs. The native navigation plugin applies existing URL policy and routes eligible external links to the system browser without a popup gesture.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/url.test.ts` and `apps/web/tauri/navigation_plugin/src/tests.rs` cover the command and URL routing.

## Prior art

- [#10719](https://github.com/macro-inc/macro/pull/10719): Switched desktop external links to popup requests.

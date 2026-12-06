---
pr: 10527
title: "fix(tauri): release native responses the page drops unread"
date: 2026-11-12
area: "tauri"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/patches/%40tauri-apps%2Fplugin-http%402.5.9.patch"
  - "apps/web/src/lib/tauri/http-plugin.test.ts"
  - "nix-support/node_modules-hashes.json"
severity: user-facing
source: enriched
---

# fix(tauri): release native responses the page drops unread

[#10527](https://github.com/macro-inc/macro/pull/10527), merged 2026-11-12.

## Symptom

Native HTTP responses dropped without consuming their bodies could remain open and interfere with other requests on the connection.

## Root cause

The plugin released resources on read or cancellation, while WebKit retained streams whose callbacks shared a scope with the response.

## Fix

Create body callbacks in their own scope and register a reachability marker that remains alive while the body is readable. Release unread native resources when the marker is collected.

## How it was found

Forced collections in an iOS simulator showed dropped responses staying alive before the change.

## Prevention

Updated native response lifecycle coverage in `lib/tauri/http-plugin.test.ts`.

## Prior art

None found.

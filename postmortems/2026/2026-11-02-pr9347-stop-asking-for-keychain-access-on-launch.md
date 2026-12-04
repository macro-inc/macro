---
pr: 9347
title: "fix(desktop): stop asking for keychain access on launch"
date: 2026-11-02
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/desktop-cef/src/main.rs"
severity: user-facing
source: enriched
---

# fix(desktop): stop asking for keychain access on launch

[#9347](https://github.com/macro-inc/macro/pull/9347), merged 2026-11-02.

## Symptom

The macOS desktop app could prompt for keychain access on launch.

## Root cause

Release CEF builds used the system secret store for Chromium's cookie encryption, so macOS checked the keychain item's ACL against the app signature.

## Fix

`desktop-cef/src/main.rs` selects `SecretStorage::Mock` in release as well as development. API authentication continues to use the app's native HTTP cookie jar.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

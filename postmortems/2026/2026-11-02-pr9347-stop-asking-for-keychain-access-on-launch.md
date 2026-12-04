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
source: backfilled
---

# fix(desktop): stop asking for keychain access on launch

[#9347](https://github.com/macro-inc/macro/pull/9347), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

The macOS app asks for keychain access at startup. Chromium's `os_crypt` keeps its cookie key in a "Chromium Safe Storage" keychain item whose ACL macOS checks against the code signature, and release CEF builds used the system store (the CEF runtime only mocks it in dev builds).

## Fix

- Use the CEF runtime's mock keychain (`SecretStorage::Mock`) in every build, so the app never reads the keychain.
- Sign-in is unaffected: API requests go through the native HTTP client, whose cookie jar lives in Application Support. Only Chromium's own cookies (the login hint, attribution and identity-provider cookies, embeds) change key, and they are dropped once.
- Document the choice in `desktop-cef/AGENTS.md`.

Requires a native macOS release.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

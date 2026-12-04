---
pr: 8614
title: "fix(desktop): read the provisioning profile without a keychain"
date: 2026-10-26
area: "desktop"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix(desktop): read the provisioning profile without a keychain

[#8614](https://github.com/macro-inc/macro/pull/8614), merged 2026-10-26.

## Symptom

Signed macOS DMG builds failed with a certificate import write-permission error while decoding the provisioning profile.

## Root cause

`security cms -D` imported certificates into a keychain unavailable to the Nix build user.

## Fix

`nix/tauri-desktop.nix` extracts the profile plist with `openssl smime -verify -noverify`. The decode avoids keychain import and feeds the existing profile checks.

## How it was found

The Build DMG with Nix job reported the keychain write error.

## Prevention

No new regression test added.

## Prior art

- [#8566](https://github.com/macro-inc/macro/pull/8566): Introduced the provisioning profile decode that attempted keychain import.

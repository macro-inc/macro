---
pr: 8614
title: "fix(desktop): read the provisioning profile without a keychain"
date: 2026-10-26
area: "desktop"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: backfilled
---

# fix(desktop): read the provisioning profile without a keychain

[#8614](https://github.com/macro-inc/macro/pull/8614), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Signed macOS builds fail in `Build DMG with Nix` ([run 39942396810](https://github.com/macro-inc/macro/actions/runs/39942396810)):

```
security: cert import failed: Write permissions error.
security: problem decoding
```

#8566 decodes the Developer ID provisioning profile with `security cms -D`, which also imports the profile's certificates into the user's keychain. The Nix build user has no writable keychain, so the decode fails. No earlier build reached this code because the profile secret was missing until today.

## Fix

- `nix/tauri-desktop.nix`: decode the profile with `openssl smime -verify -noverify`, which extracts the same plist without a keychain. The bundle ID and entitlement checks after it are unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

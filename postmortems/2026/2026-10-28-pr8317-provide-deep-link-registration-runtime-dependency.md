---
pr: 8317
title: "fix(desktop): provide deep-link registration runtime dependency"
date: 2026-10-28
area: "desktop"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix(desktop): provide deep-link registration runtime dependency

[#8317](https://github.com/macro-inc/macro/pull/8317), merged 2026-10-28.

## Symptom

The Linux Nix desktop app could fail to register deep links.

## Root cause

The wrapped app's runtime path did not include `update-desktop-database`.

## Fix

`nix/tauri-desktop.nix` adds `desktop-file-utils` to the runtime path. Deep-link registration can find the installed utility.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

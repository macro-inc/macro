---
pr: 10369
title: "fix(nix): include cache-turso SQL files in the desktop build's source fileset"
date: 2026-11-12
area: "nix"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: backfilled
---

# fix(nix): include cache-turso SQL files in the desktop build's source fileset

[#10369](https://github.com/macro-inc/macro/pull/10369), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

`nix build .#tauri-desktop` fails on main: crane's filtered source omits `crates/client/cache-turso/src/storage/contact_search.sql`, which `contact_search.rs` embeds with `include_str!`. The desktop release workflows (`build_appimage_on_tag.yml`, `build_desktop_on_tag.yml`) build with this expression, so Linux desktop releases from main are broken.

Found by the Desktop Factory's Linux lane on big-pickle.

## Fix

Add every `*.sql` under `crates/client/cache-turso/src` to the Tauri app's `extraFileset` in `nix/tauri-desktop.nix`, so future embedded queries don't need another entry. No other non-Rust `include_str!` assets in the desktop app's path crates were missing from the fileset (`schema.graphql` was already included).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

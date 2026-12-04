---
pr: 9556
title: "fix(nix): update the Darwin node_modules hash after @date-fns/utc"
date: 2026-11-04
area: "nix"
crates: []
paths:
  - "nix-support/node_modules-hashes.json"
severity: user-facing
source: enriched
---

# fix(nix): update the Darwin node_modules hash after @date-fns/utc

[#9556](https://github.com/macro-inc/macro/pull/9556), merged 2026-11-04.

## Symptom

The Darwin dependency check and macOS Nix build failed on main with a hash mismatch.

## Root cause

The lockfile changed in #9422 while `nix-support/node_modules-hashes.json` retained the previous Darwin hash.

## Fix

The file updates the `aarch64-darwin` hash to the value computed for the current lockfile. The fixed-output dependency derivation now expects the updated input.

## How it was found

The failed Darwin check printed the computed hash in its mismatch output.

## Prevention

No new regression test added.

## Prior art

- [#9422](https://github.com/macro-inc/macro/pull/9422): added the dependency that changed the Darwin output hash.

---
pr: 9556
title: "fix(nix): update the Darwin node_modules hash after @date-fns/utc"
date: 2026-11-04
area: "nix"
crates: []
paths:
  - "nix-support/node_modules-hashes.json"
severity: user-facing
source: backfilled
---

# fix(nix): update the Darwin node_modules hash after @date-fns/utc

[#9556](https://github.com/macro-inc/macro/pull/9556), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

#9422 added `@date-fns/utc` and auto-merged before its Darwin `node_modules` hash was corrected, so `check Darwin node_modules nix` and the macOS nix build of `.#js-node-modules` fail on main.

## Fix

- Set `aarch64-darwin` in `nix-support/node_modules-hashes.json` to the hash CI computed for the current lockfile (`sha256-EG8J…O40=`, from the failed check's mismatch output).

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

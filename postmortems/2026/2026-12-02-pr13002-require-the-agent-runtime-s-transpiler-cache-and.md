---
pr: 13002
title: "fix(macro-box): require the agent runtime's transpiler cache and fail a broken prewarm"
date: 2026-12-02
area: "macro-box"
crates: []
paths:
  - "nix/macro-box/AGENTS.md"
  - "nix/macro-box/_firecracker-restore.nix"
  - "nix/macro-box/files/start-agent"
  - "nix/macro-box/files/test-start-agent.sh"
severity: user-facing
source: backfilled
---

# fix(macro-box): require the agent runtime's transpiler cache and fail a broken prewarm

[#13002](https://github.com/macro-inc/macro/pull/13002), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

#12650 shipped Bun's transpiler cache with the agent runtime but kept two quiet fallbacks: `start-agent` used Bun's default cache when a runtime had none, and the golden snapshot's prewarm only logged when loading the runtime failed. Every runtime built since #12650 ships the cache, and agent teammates have no older runtimes to keep working, so both should fail loudly.

## Fix

- `start-agent` exits 78 (a configuration error) when the selected runtime has no `transpiler-cache`, and says so.
- `macro-prewarm` fails when loading the agent runtime's start exits with anything but 78, so a broken runtime or cache fails the golden boot instead of being snapshotted.
- `test-start-agent.sh` B14 covers both the cache being passed to Bun and a runtime without one exiting 78.
- `nix/macro-box/AGENTS.md` describes both.

Agent teammate computers only: the prewarm runs in the shared golden boot but loads only the agent runtime.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

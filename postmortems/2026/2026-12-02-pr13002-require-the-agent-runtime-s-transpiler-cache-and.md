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
source: enriched
---

# fix(macro-box): require the agent runtime's transpiler cache and fail a broken prewarm

[#13002](https://github.com/macro-inc/macro/pull/13002), merged 2026-12-02.

## Symptom

A runtime missing its packaged cache could start with a fallback cache. Snapshot prewarming could also continue when loading the runtime failed.

## Root cause

`start-agent` fell back to Bun's default cache, and `macro-prewarm` only logged runtime-load failures.

## Fix

The launcher exits with configuration status 78 when the selected runtime lacks its cache. Prewarming propagates failures other than status 78 so broken runtimes fail the snapshot build.

## How it was found

The earlier packaging change's audit found the fallback paths.

## Prevention

Case B14 in `nix/macro-box/files/test-start-agent.sh` checks the cache value and missing-cache exit.

## Prior art

- [#12650](https://github.com/macro-inc/macro/pull/12650): started shipping the runtime transpiler cache.

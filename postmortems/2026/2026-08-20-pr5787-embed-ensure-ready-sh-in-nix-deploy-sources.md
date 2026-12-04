---
pr: 5787
title: "fix(agent_harness): embed ensure_ready.sh in nix deploy sources"
date: 2026-08-20
area: "agent_harness"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/src/outbound/provision.rs"
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(agent_harness): embed ensure_ready.sh in nix deploy sources

[#5787](https://github.com/macro-inc/macro/pull/5787), merged 2026-08-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Include `.sh` in the Nix `assetFilter` so the readiness script survives source pruning
- Resolve the script from `CARGO_MANIFEST_DIR` instead of a path relative to `provision.rs`

## How it was found

_not recorded_

## Prevention

- Not run (requested no validation)



<div><a href="https://cursor.com/agents/bc-0928dcec-cbb3-4347-b2a4-32e58eab7841?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-0928dcec-cbb3-4347-b2a4-32e58eab7841&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

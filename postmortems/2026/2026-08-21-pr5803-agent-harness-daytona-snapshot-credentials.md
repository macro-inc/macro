---
pr: 5803
title: "fix: agent harness Daytona snapshot credentials"
date: 2026-08-21
area: "repo"
crates: []
paths:
  - ".github/workflows/ensure_daytona_snapshot.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/ensure_daytona_snapshot.rs"
severity: ci
source: enriched
---

# fix: agent harness Daytona snapshot credentials

[#5803](https://github.com/macro-inc/macro/pull/5803), merged 2026-08-21.

## Symptom

The agent snapshot workflow attempted its snapshot operations without authenticating the CLI.

## Root cause

The snapshot job lacked a login step before issuing provider commands.

## Fix

`.github/workflows/ensure_daytona_snapshot.yml` authenticates with the configured API key. `tooling/xtask/crates/xtask_workflows/src/workflows/ensure_daytona_snapshot.rs` adds the same step to the generator.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

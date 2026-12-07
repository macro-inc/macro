---
pr: 11559
title: "fix(ci): give the Darwin node_modules check 45 minutes"
date: 2026-11-20
area: "ci"
crates: []
paths:
  - ".github/workflows/check_node_modules_nix.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/check_node_modules_nix.rs"
severity: ci
source: enriched
---

# fix(ci): give the Darwin node_modules check 45 minutes

[#11559](https://github.com/macro-inc/macro/pull/11559), merged 2026-11-20.

## Symptom

The Darwin node_modules Nix check repeatedly timed out on a cold macOS runner.

## Root cause

The workflow's 15-minute limit did not allow for slow downloads of uncached toolchain artifacts.

## Fix

The workflow generator and generated Darwin check raise the timeout to 45 minutes. The additional time accommodates cold cache downloads.

## How it was found

CI runs showed the toolchain download progressing slowly before the job timed out.

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 5005
title: "fix(ci): mask the Namespace sccache token in workflow logs"
date: 2026-07-18
area: "ci"
crates: []
paths:
  - ".github/workflows/preview-fly.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps.rs"
severity: ci
source: enriched
---

# fix(ci): mask the Namespace sccache token in workflow logs

[#5005](https://github.com/macro-inc/macro/pull/5005), merged 2026-07-18.

## Symptom

The preview CI workflow printed an exported cache credential in subsequent step environment dumps.

## Root cause

The generated cache setup exported dynamic credentials before registering them for masking, so the workflow runner did not automatically redact them.

## Fix

`preview-fly.yml` and its generator in `xtask_workflows/src/workflows/steps.rs` mask values for token, secret, and password keys before exporting the environment. Ordinary settings remain visible in logs.

## How it was found

The credential appeared in workflow step environment logs.

## Prevention

No new regression test added.

## Prior art

None found.

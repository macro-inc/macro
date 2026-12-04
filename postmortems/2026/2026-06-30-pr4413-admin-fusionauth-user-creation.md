---
pr: 4413
title: "fix(local): admin fusionauth user creation"
date: 2026-06-30
area: "local"
crates: []
paths:
  - "rust/cloud-storage/tools/xtask/src/local/kickstart.rs"
severity: user-facing
source: enriched
---

# fix(local): admin fusionauth user creation

[#4413](https://github.com/macro-inc/macro/pull/4413), merged 2026-06-30.

## Symptom

_not recorded_

## Root cause

Local kickstart configured passwordless sign-in without provisioning a user.

## Fix

In `tools/xtask/src/local/kickstart.rs`, the FusionAuth kickstart adds an explicit user provisioning step. This provides a local user during setup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

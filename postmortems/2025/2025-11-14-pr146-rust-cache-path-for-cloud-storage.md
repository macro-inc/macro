---
pr: 146
title: "fix(ci): rust cache path for cloud-storage"
date: 2025-11-14
area: "ci"
crates: []
paths:
  - ".github/actions/setup-rust/action.yml"
severity: ci
source: enriched
---

# fix(ci): rust cache path for cloud-storage

[#146](https://github.com/macro-inc/macro/pull/146), merged 2025-11-14.

## Symptom

The Rust setup action used the wrong workspace directory for its cloud-storage cache.

## Root cause

The `workspaces` input in `.github/actions/setup-rust/action.yml` still pointed to `cloud-storage`.

## Fix

Set `workspaces` to `rust/cloud-storage`. The cache action now targets the nested Rust workspace.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

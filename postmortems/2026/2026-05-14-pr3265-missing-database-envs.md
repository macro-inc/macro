---
pr: 3265
title: "fix: missing database envs"
date: 2026-05-14
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/justfile"
severity: user-facing
source: enriched
---

# fix: missing database envs

[#3265](https://github.com/macro-inc/macro/pull/3265), merged 2026-05-14.

## Symptom

`cargo clippy --all-features` failed because database environment variables were missing.

## Root cause

`setup_test_envs` in `rust/cloud-storage/justfile` did not write `DATABASE_URL` for the MCP client and document storage service.

## Fix

The setup recipe adds the database URL to both service-level environment files. The all-features lint run can load it from those directories.

## How it was found

The PR body records a failing `cargo clippy --all-features` run.

## Prevention

`rust/cloud-storage/justfile` extends `setup_test_envs` to populate both crate-local database environments.

## Prior art

- [#356](https://github.com/macro-inc/macro/pull/356): previously fixed where environment files were written for CI.

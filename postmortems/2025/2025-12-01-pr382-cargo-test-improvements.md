---
pr: 382
title: "fix(ci): cargo test improvements"
date: 2025-12-01
area: "ci"
crates: []
paths:
  - ".github/workflows/code-check-cloud-storage.yml"
severity: ci
source: enriched
---

# fix(ci): cargo test improvements

[#382](https://github.com/macro-inc/macro/pull/382), merged 2025-12-01.

## Symptom

Cloud-storage CI forcibly reinstalled `just`, `sqlx-cli`, and `cargo-nextest` during test setup even when their commands were available.

## Root cause

`.github/workflows/code-check-cloud-storage.yml` used unconditional `cargo install --force` commands for all three tools.

## Fix

The workflow checks for `just`, `sqlx`, and `cargo-nextest` before installing them. It also switches the two jobs to `linux-latest-middy` and `linux-latest-beefy` and removes their `runs-on/action` steps.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

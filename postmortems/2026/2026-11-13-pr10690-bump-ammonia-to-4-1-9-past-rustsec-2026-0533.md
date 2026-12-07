---
pr: 10690
title: "fix(deps): bump ammonia to 4.1.9 past RUSTSEC-2026-0533"
date: 2026-11-13
area: "deps"
crates: []
paths:
  - "Cargo.lock"
  - "Cargo.toml"
severity: user-facing
source: enriched
---

# fix(deps): bump ammonia to 4.1.9 past RUSTSEC-2026-0533

[#10690](https://github.com/macro-inc/macro/pull/10690), merged 2026-11-13.

## Symptom

Cargo Deny failed on main and pull requests after an advisory was published for the locked sanitizer version.

## Root cause

The workspace resolved `ammonia` 4.1.8, which was affected by RUSTSEC-2026-0533.

## Fix

Raise the requirement in `Cargo.toml` and update the lockfile to patched version 4.1.9. Keep advisory enforcement active.

## How it was found

The new advisory caused `cargo deny check` to fail on main.

## Prevention

No new regression test added.

## Prior art

None found.

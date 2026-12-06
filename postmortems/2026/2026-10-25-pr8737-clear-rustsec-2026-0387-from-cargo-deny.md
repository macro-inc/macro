---
pr: 8737
title: "fix(deps): clear RUSTSEC-2026-0387 from cargo-deny"
date: 2026-10-25
area: "deps"
crates: []
paths:
  - "Cargo.lock"
  - "deny.toml"
severity: user-facing
source: enriched
---

# fix(deps): clear RUSTSEC-2026-0387 from cargo-deny

[#8737](https://github.com/macro-inc/macro/pull/8737), merged 2026-10-25.

## Symptom

Cargo Deny failed on open PRs after an advisory was published for `crypto-bigint`.

## Root cause

The dependency graph contained an affected 0.7 release and a transitive 0.5 release with no patched version.

## Fix

The lockfile updates the 0.7 dependency to 0.7.6. `deny.toml` records the advisory exception and dependency reason for 0.5.5.

## How it was found

Cargo Deny's advisory check reported `RUSTSEC-2026-0387`.

## Prevention

No new regression test added.

## Prior art

None found.

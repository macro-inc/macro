---
pr: 12460
title: "fix(deps): patch curve25519-dalek for RUSTSEC-2026-0620"
date: 2026-12-01
area: "deps"
crates: []
paths:
  - "Cargo.lock"
  - "deny.toml"
severity: user-facing
source: enriched
---

# fix(deps): patch curve25519-dalek for RUSTSEC-2026-0620

[#12460](https://github.com/macro-inc/macro/pull/12460), merged 2026-12-01.

## Symptom

The daily Cargo Deny advisory check failed on two locked copies of the curve25519 library.

## Root cause

Both locked versions matched RUSTSEC-2026-0620.

## Fix

`Cargo.lock` updates the 5.x copy to 5.1.0. `deny.toml` documents the advisory exception for the remaining 4.1.3 copy and adds a package ban to prevent the affected 5.x version from returning.

## How it was found

The daily advisory check flagged both copies.

## Prevention

No new regression test added.

## Prior art

None found.

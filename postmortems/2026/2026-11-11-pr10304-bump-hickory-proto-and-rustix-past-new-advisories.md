---
pr: 10304
title: "fix(deps): bump hickory-proto and rustix past new advisories"
date: 2026-11-11
area: "deps"
crates: []
paths:
  - "Cargo.lock"
severity: user-facing
source: backfilled
---

# fix(deps): bump hickory-proto and rustix past new advisories

[#10304](https://github.com/macro-inc/macro/pull/10304), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

New RustSec advisories against versions pinned in `Cargo.lock` make `cargo deny check advisories` fail on every PR: RUSTSEC-2026-0486 (rustix 1.1.4) and RUSTSEC-2026-0487 through RUSTSEC-2026-0491 (hickory-proto 0.26.1).

## Fix

- Bump hickory-proto 0.26.1 → 0.26.3 and rustix 1.1.4 → 1.1.6 in `Cargo.lock`. Patch-level only; no manifest changes and no new deny exceptions.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

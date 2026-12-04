---
pr: 5712
title: "fix(deps): address RUSTSEC-2026-0258 (h2 empty DATA frames)"
date: 2026-08-18
area: "deps"
crates: []
paths:
  - "Cargo.lock"
  - "deny.toml"
severity: user-facing
source: backfilled
---

# fix(deps): address RUSTSEC-2026-0258 (h2 empty DATA frames)

[#5712](https://github.com/macro-inc/macro/pull/5712), merged 2026-08-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

cargo-deny started failing on every branch today when RUSTSEC-2026-0258 (h2 accepts/queues empty DATA frames without limit, low severity) was published. Two lockfile instances are flagged:

- **h2 0.4.14** (hyper 1.x — all our axum servers): bumped to the patched **0.4.16** via `cargo update`.
- **h2 0.3.27** (aws-smithy's legacy hyper-0.14 client): the 0.3 line has no patched release, so the advisory is added to the deny.toml ignore list with that rationale, following the list's existing AWS-pinned precedents.

`cargo deny check advisories` passes locally. Unblocks CI repo-wide.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 4659
title: "fix(teams): support trialing subscription status"
date: 2026-07-09
area: "teams"
crates: []
paths:
  - "rust/cloud-storage/teams/src/outbound/customer_repo.rs"
severity: user-facing
source: enriched
---

# fix(teams): support trialing subscription status

[#4659](https://github.com/macro-inc/macro/pull/4659), merged 2026-07-09.

## Symptom

A trialing subscription was rejected by the team customer repository.

## Root cause

The subscription check in `teams/src/outbound/customer_repo.rs` accepted only `Active`.

## Fix

Accept both `Active` and `Trialing` in the status check. Other statuses still take the rejection path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

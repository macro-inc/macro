---
pr: 2016
title: "fix: referral crate"
date: 2026-03-18
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/referral/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix: referral crate

[#2016](https://github.com/macro-inc/macro/pull/2016), merged 2026-03-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Remove the trailing question-mark operator from the mapped repository result in `referral/src/domain/service.rs`. Return the `Result` with its `ReferralError::Internal` mapping directly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

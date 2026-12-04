---
pr: 2013
title: "fix: referral todo"
date: 2026-03-18
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/referral/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix: referral todo

[#2013](https://github.com/macro-inc/macro/pull/2013), merged 2026-03-18.

## Symptom

A successful referral service operation could panic before returning.

## Root cause

The implementation in `referral/src/domain/service.rs` still reached `todo!()` after the awaited call succeeded.

## Fix

The referral implementation removes the placeholder panic. It returns the result of the existing service work.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

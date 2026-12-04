---
pr: 4280
title: "fix(gmail): paywall additional inboxes, keep first inbox free"
date: 2026-06-29
area: "gmail"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/link/gmail.rs"
  - "rust/cloud-storage/authentication_service/src/api/link/gmail/test.rs"
severity: user-facing
source: backfilled
---

# fix(gmail): paywall additional inboxes, keep first inbox free

[#4280](https://github.com/macro-inc/macro/pull/4280), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Restores the professional-subscription gate on `/link/gmail` that #4277 removed, but only paywalls when the user already has an inbox — so free users can still link their first inbox. Supersedes #4277's blanket removal with the proper "first inbox free" gating, and adds a unit test safeguarding the decision.

Macro task: https://macro.com/app/task/019ef4c3-ac39-79b1-83ff-e0b19c520cd8

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 1132
title: "fix: add in missing env var"
date: 2026-01-22
area: "repo"
crates: []
paths:
  - "infra/stacks/authentication-service/index.ts"
severity: internal
source: backfilled
---

# fix: add in missing env var

[#1132](https://github.com/macro-inc/macro/pull/1132), merged 2026-01-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The stripe checkout stuff wasn't using the existing STRIPE_PRICE_ID and defaults to our test id if not provided.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

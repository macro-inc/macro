---
pr: 991
title: "fix(email-service): Only send delete messages once daily, during the night"
date: 2026-01-14
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_refresh_handler/src/handler.rs"
  - "rust/cloud-storage/target/lambda/email_refresh_handler/bootstrap.zip"
severity: user-facing
source: backfilled
---

# fix(email-service): Only send delete messages once daily, during the night

[#991](https://github.com/macro-inc/macro/pull/991), merged 2026-01-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Can be taxing on DB if there are a lot of links to delete.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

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
source: enriched
---

# fix(email-service): Only send delete messages once daily, during the night

[#991](https://github.com/macro-inc/macro/pull/991), merged 2026-01-14.

## Symptom

Frequent runs of email refresh could tax the database when many links needed deletion.

## Root cause

`email_refresh_handler/src/handler.rs` sent refresh and delete messages on every run.

## Fix

The handler sends delete messages only in the 05:00 UTC hour. Refresh messages still go out on other runs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

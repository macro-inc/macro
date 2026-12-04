---
pr: 4277
title: "fix(gmail): auth service paywall"
date: 2026-06-23
area: "gmail"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/link/gmail.rs"
severity: user-facing
source: enriched
---

# fix(gmail): auth service paywall

[#4277](https://github.com/macro-inc/macro/pull/4277), merged 2026-06-23.

## Symptom

Free users could not start linking their email inbox.

## Root cause

`init_gmail_link_handler` in `rust/cloud-storage/authentication_service/src/api/link/gmail.rs` required `ReadProfessionalFeatures` before starting the link flow.

## Fix

The handler removes the professional permission rejection. A free account can proceed through inbox linking.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4105](https://github.com/macro-inc/macro/pull/4105): Made the permission check effective in this handler.

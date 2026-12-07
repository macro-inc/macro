---
pr: 5081
title: "fix cargo deny ammonia advisory"
date: 2026-07-22
area: "unknown"
crates:
  - "email_service"
paths:
  - "Cargo.lock"
  - "services/email_service/Cargo.toml"
severity: user-facing
source: enriched
---

# fix cargo deny ammonia advisory

[#5081](https://github.com/macro-inc/macro/pull/5081), merged 2026-07-22.

## Symptom

Cargo Deny flagged an advisory for the email service's HTML sanitization dependency.

## Root cause

`services/email_service/Cargo.toml` specified `ammonia` 4.1.3.

## Fix

The service updates `ammonia` to 4.1.4. That addresses the dependency version flagged by Cargo Deny.

## How it was found

Cargo Deny reported the advisory.

## Prevention

No new regression test added.

## Prior art

None found.

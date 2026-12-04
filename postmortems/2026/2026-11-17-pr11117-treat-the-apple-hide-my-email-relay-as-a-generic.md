---
pr: 11117
title: "fix(teams): treat the Apple Hide My Email relay as a generic domain"
date: 2026-11-17
area: "teams"
crates:
  - "generic_email_domains"
paths:
  - "crates/generic_email_domains/src/lib.rs"
  - "crates/generic_email_domains/src/test.rs"
severity: user-facing
source: enriched
---

# fix(teams): treat the Apple Hide My Email relay as a generic domain

[#11117](https://github.com/macro-inc/macro/pull/11117), merged 2026-11-17.

## Symptom

Apple relay sign-ups could be automatically joined to an unrelated team.

## Root cause

The shared generic domain list treated the relay domain as a company domain eligible for team auto-join.

## Fix

Add the relay domain to `GENERIC_EMAIL_DOMAINS` in `crates/generic_email_domains/src/lib.rs`. Its consumers now treat those addresses as personal for new team configuration and onboarding.

## How it was found

_not recorded_

## Prevention

Add a case-insensitive domain regression in `crates/generic_email_domains/src/test.rs`.

## Prior art

None found.

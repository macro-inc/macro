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
source: backfilled
---

# fix(teams): treat the Apple Hide My Email relay as a generic domain

[#11117](https://github.com/macro-inc/macro/pull/11117), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Sign in with Apple's "Hide My Email" gives each person a unique address on one shared domain, `privaterelay.appleid.com`. The shared generic-domain list in `crates/generic_email_domains` did not contain it (the CRM's separate list does), so the relay domain was treated as a company domain. The first relay user to create a team claimed it as the team's auto-join domain, and every later relay sign-up was joined into that team, with a DM to every member.

## Fix

- Add `privaterelay.appleid.com` to `GENERIC_EMAIL_DOMAINS`, with a test that it is generic regardless of case.

Every consumer of the list changes for relay addresses, as intended:

- Team creation no longer stores the relay domain as the team's auto-join domain, and the auto-join toggle refuses it.
- Onboarding no longer suggests a domain team to a relay user.
- `email_service` no longer opens colleague DMs between relay addresses.
- The mobile welcome email treats a relay address as personal and skips it, like other consumer domains.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 10684
title: "fix(email): keep retrying Outlook mail through a provider outage"
date: 2026-11-13
area: "email"
crates:
  - "email"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: enriched
---

# fix(email): keep retrying Outlook mail through a provider outage

[#10684](https://github.com/macro-inc/macro/pull/10684), merged 2026-11-13.

## Symptom

A long Outlook outage could exhaust retries and abandon messages that would otherwise reconcile when the provider recovered.

## Root cause

The retry policy in `email/src/domain/mailbox.rs` applied the same 50-failure cap to transient provider errors and persistent failures.

## Fix

Keep backing off transient provider failures. Stop counting them once the delay reaches 30 minutes, while keeping the abandonment cap for other failures.

## How it was found

_not recorded_

## Prevention

`email/src/domain/mailbox/test.rs` covers retry classification, and `mailbox_pg/test/retries.rs` verifies that provider outages do not abandon a queued message.

## Prior art

- [#10107](https://github.com/macro-inc/macro/pull/10107): Added the abandonment policy for permanently failing Outlook messages.

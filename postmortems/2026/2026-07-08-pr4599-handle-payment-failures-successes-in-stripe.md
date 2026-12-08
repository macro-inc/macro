---
pr: 4599
title: "fix(stripe): handle payment failures/successes in stripe webhook"
date: 2026-07-08
area: "stripe"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/stripe_webhook.rs"
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/stripe_webhook/test.rs"
  - "rust/cloud-storage/roles_and_permissions/src/domain/service.rs"
  - "rust/cloud-storage/roles_and_permissions/src/domain/service/test.rs"
  - "rust/cloud-storage/teams/src/domain/team_service/test.rs"
severity: user-facing
source: enriched
---

# fix(stripe): handle payment failures/successes in stripe webhook

[#4599](https://github.com/macro-inc/macro/pull/4599), merged 2026-07-08.

## Symptom

Invoice payment failures and later successful payments did not reliably change premium access.

## Root cause

`stripe_webhook.rs` did not route invoice payment events to a handler. The roles service also omitted past-due and incomplete-expired states from its role removal path.

## Fix

The webhook maps invoice payment events to access outcomes and accounts for other active subscriptions. `rust/cloud-storage/roles_and_permissions/src/domain/service.rs` treats past-due and incomplete-expired as role removal states.

## How it was found

_not recorded_

## Prevention

`stripe_webhook/test.rs` covers event outcomes and other active subscriptions. `roles_and_permissions/src/domain/service/test.rs` asserts role removal for both payment-failure statuses.

## Prior art

- [#2430](https://github.com/macro-inc/macro/pull/2430): Earlier webhook fix for incomplete subscription status transitions.

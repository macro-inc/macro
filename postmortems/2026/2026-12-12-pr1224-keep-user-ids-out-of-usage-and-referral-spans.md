---
pr: 1224
title: "fix(ai-usage): keep user ids out of usage and referral spans"
date: 2026-12-12
area: "observability"
crates:
  - "ai_usage_core"
  - "ai_usage_inbound"
  - "referral_core"
  - "referral_inbound"
  - "referral_outbound"
paths:
  - "Cargo.lock"
  - "crates/billing/ai_usage/core/Cargo.toml"
  - "crates/billing/ai_usage/core/src/service.rs"
  - "crates/billing/ai_usage/core/src/service/test.rs"
  - "crates/billing/ai_usage/inbound/src/axum_router.rs"
  - "crates/billing/referral/core/src/service.rs"
  - "crates/billing/referral/inbound/src/axum_router/send_invite.rs"
  - "crates/billing/referral/outbound/src/pg_referral_repo.rs"
  - "deny.toml"
  - "postmortems/2026/2026-12-12-pr1224-keep-user-ids-out-of-usage-and-referral-spans.md"
severity: user-facing
source: written
---

# fix(ai-usage): keep user ids out of usage and referral spans

[#1224](https://github.com/macro-inc/macro-internal/pull/1224), opened 2026-12-12.

## Symptom

`ai_usage.record` (about 46k spans a day) exported the user's email address
as `user_id`; the usage report and pricing spans and handlers recorded the
admin's address as `actor`. The referral service and repo spans recorded the
user's address, the invite spans the recipient's, and a reward failure log
the referrer's.

## Root cause

A `MacroUserId` / `MacroUserIdStr` prints the email address by `Display` and
`Debug`. `#[tracing::instrument(skip(self))]` recorded the user arguments, and
the record and handler spans named them as `user_id` or `actor` fields.

## Fix

Drop the `user_id` and `actor` fields, skip identity and recipient arguments,
and log the referral's tracking id instead of the referrer.

## How it was found

A security audit of spans against `.agents/rules/observability.md`.

## Prevention

A test exports the usage spans to memory and fails if any attribute holds an
address. The repo-wide ast-grep rules from
[#1208](https://github.com/macro-inc/macro-internal/pull/1208) cover these
crates once their `ignores` entries are dropped.

## Prior art

- [#1213](https://github.com/macro-inc/macro-internal/pull/1213) `postmortems/2026/2026-12-12-pr1213-keep-payer-and-user-ids-out-of-billing-spans.md`: the same leak in the sibling `ai_billing` crates, with the same in-memory span test.
- [#1070](https://github.com/macro-inc/macro-internal/pull/1070) `postmortems/2026/2026-12-11-pr1070-keep-the-callers-address-off-the-access-lookups-spans.md`: a partial `skip` leaks the rest; check the repo layer too.
- [#682](https://github.com/macro-inc/macro-internal/pull/682) `postmortems/2026/2026-12-10-pr682-keep-email-addresses-out-of-authentication-service-spans-and-logs.md`: log events leak the same way as span fields.
- [#11163](https://github.com/macro-inc/macro/pull/11163) `postmortems/2026/2026-11-18-pr11163-keep-user-email-addresses-out-of-spans-and-logs.md`: `#[instrument]` must skip identity arguments.

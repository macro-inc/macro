---
pr: 1278
title: "fix(authorization): record opaque ids, not emails, on authorization spans"
date: 2026-12-12
area: "authorization"
crates:
  - "macro_authorization_core"
paths:
  - "Cargo.lock"
  - "crates/platform/auth/macro_authorization/core/Cargo.toml"
  - "crates/platform/auth/macro_authorization/core/src/service.rs"
  - "crates/platform/auth/macro_authorization/core/src/service/test.rs"
  - "deny.toml"
  - "postmortems/2026/2026-12-12-pr1278-record-opaque-ids-not-emails-on-authorization-spans.md"
severity: user-facing
source: written
---

# fix(authorization): record opaque ids, not emails, on authorization spans

[#1278](https://github.com/macro-inc/macro-internal/pull/1278), opened 2026-12-12.

## Symptom

The `authorize_bot` and `authorize_harness` spans exported the acting user's
Macro user id as `acting_user_id`, and `authorize_user_api_key` and
`authorize_delegated_user_api_key` exported the key owner's as `user_id`. A
Macro user id is the person's email address, so every bot, harness and API key
request sent an address to the trace store.

## Root cause

The service declared the fields `Empty` and filled them with
`Span::current().record(..)` from `macro_user_id` / `user_context.user_id`.
The span lint rules read `#[instrument]` attributes and logging macros, not
`Span::record` calls, so nothing flagged it.

## Fix

Record the verified user's FusionAuth id instead (`acting_fusion_user_id` on
the bot and harness spans, `fusion_user_id` on the API key spans), beside the
opaque bot, harness, token and grant ids already there.

## How it was found

Security audit, by reading the authorization service.

## Prevention

`authorization_spans_record_opaque_ids_never_the_users_email` exports all four
spans through OpenTelemetry and fails if any attribute holds an address or the
key. `Span::record` calls stay outside the ast-grep span rules.

## Prior art

- [#1229](https://github.com/macro-inc/macro-internal/pull/1229): same leak in harness and dictation spans; fixed the same way, opaque id plus span test.
- [#11784](https://github.com/macro-inc/macro/pull/11784): import spans recorded the email; switched to the opaque user id.
- [#1208](https://github.com/macro-inc/macro-internal/pull/1208) (open): adds the user-id ast-grep rules this crate now passes.

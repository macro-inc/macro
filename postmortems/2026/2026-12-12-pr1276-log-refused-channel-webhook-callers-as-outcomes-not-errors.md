---
pr: 1276
title: "fix(bots): log refused channel webhook callers as outcomes, not errors"
date: 2026-12-12
area: "observability"
crates:
  - "bots_inbound"
paths:
  - "crates/ai/cloud_agents/bots/inbound/Cargo.toml"
  - "crates/ai/cloud_agents/bots/inbound/src/channel_webhook_router.rs"
  - "crates/ai/cloud_agents/bots/inbound/src/channel_webhook_router/tests.rs"
  - "deny.toml"
severity: internal
source: written
---

# fix(bots): log refused channel webhook callers as outcomes, not errors

[#1276](https://github.com/macro-inc/macro-internal/pull/1276), opened 2026-12-12.

## Symptom

A caller retrying the channel bot webhook with a dead token logged an ERROR
about every 90 seconds (942 in a day, up from about 25), burying real faults.
The handler's span also carried the acting user's email address.

## Root cause

`post_channel_webhook_handler` was `#[tracing::instrument(err)]`, which logs
every `Err` at ERROR, including `BotError::Unauthorized`, a caller's mistake
answered 401. `record_preferred_bot` recorded `acting_user.macro_user_id`, which
prints the email address, as `acting_user_id`.

## Fix

Drop `err` from the handler, record an `outcome` field on its span, and log 4xx
refusals at INFO; 5xx faults stay at ERROR in `into_response`. Stop recording the
acting user; the span keeps the bot and token ids.

## How it was found

A sweep of production ERROR logs by volume.

## Prevention

Span-capture tests: an invalid token answers 401 with `outcome="unauthorized"`
and no ERROR event, and an acting-user post leaves no email on the handler span.

## Prior art

- [#1249](https://github.com/macro-inc/macro-internal/pull/1249) `postmortems/2026/2026-12-12-pr1249-log-expected-ping-and-token-revocation-refusals-at-info-not-error.md`: expected refusals are outcomes logged at INFO, not `instrument(err)` errors.
- [#1228](https://github.com/macro-inc/macro-internal/pull/1228) `postmortems/2026/2026-12-12-pr1228-keep-macro-user-ids-out-of-github-webhook-and-custom-source-spans.md`: a `MacroUserIdStr` prints the email; keep it off spans, including late `span.record` calls.
- Pattern: `instrument(err)` on handlers turns every 4xx into an ERROR; record the outcome instead.

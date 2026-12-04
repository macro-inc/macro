---
pr: 7891
title: "fix(email): log expected Gmail rate-limit refusals below error"
date: 2026-10-11
area: "email"
crates:
  - "email_api_client"
  - "email_service"
paths:
  - "crates/email_api_client/src/domain/service.rs"
  - "crates/email_api_client/src/domain/service/attachments.rs"
  - "crates/email_api_client/src/domain/service/blocklist.rs"
  - "crates/email_api_client/src/domain/service/contacts.rs"
  - "crates/email_api_client/src/domain/service/labels.rs"
  - "crates/email_api_client/src/domain/service/messages.rs"
  - "crates/email_api_client/src/domain/service/send.rs"
  - "crates/email_api_client/src/domain/service/subscription.rs"
  - "crates/email_api_client/src/domain/service/sync.rs"
  - "services/email_service/src/pubsub/backfill/error_handlers.rs"
  - "services/email_service/src/pubsub/gmail_ops/error_handlers.rs"
  - "services/email_service/src/pubsub/inbox_sync/error_handlers.rs"
severity: user-facing
source: backfilled
---

# fix(email): log expected Gmail rate-limit refusals below error

[#7891](https://github.com/macro-inc/macro/pull/7891), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

Initial backfills drive almost all of the refusals.

- Each `ListThreads` page enqueues 500 `BackfillThread` messages at once.
- 25 workers per queue on each of 3–10 ECS tasks pull them within seconds, while the link's 60 s limiter window is already full from the previous page's message and attachment fetches.
- The page is refused, redelivered after the 60 s SQS visibility timeout, and then succeeds.

Every refused attempt logged one ERROR (from `#[instrument(err)]`) and one WARN (from the backfill handler).

**Retries and backoff are not amplifying Gmail 429s.**

- Neither `gmail_client` nor `email_api_client` retries in-process.
- Workers retry only through SQS redelivery, which waits at least 60 s, or through the retry queues.
- The real 429s are "Too many concurrent requests for user": per-mailbox concurrency fan-out, which the units-per-window limiter doesn't bound.

Removing the wasted first attempt itself, not just its logs, needs backfill pacing (e.g. limiter-provided `retry_after` with `ChangeMessageVisibility`, or `DelaySeconds` spread on enqueue). That's a recommended follow-up, not part of this PR.

## Fix

Nearly all of `email-service-pubsub-workers-prod`'s ERROR and WARN volume comes from our own Redis rate limiter refusing Gmail calls, plus the pubsub handlers repeating those refusals. These refusals are expected backpressure: the limiter caps throughput as designed, and every refused operation is retried later or deliberately dropped. This PR logs them at DEBUG. Real failures, including Gmail 429s, stay at ERROR, and non-rate-limit retries stay at WARN.

- `email_api_client`: each `EmailApiClientServiceImpl` operation used `#[instrument(err)]`, which logs at a fixed ERROR level. Operations now log through `log_operation_error`: `RateLimited { origin: Local }` (refused before any Gmail request) at DEBUG, everything else at ERROR.
  - Exception: `list_contacts` and `list_other_contacts` keep `#[instrument(err)]`, because [#7887](https://github.com/macro-inc/macro/pull/7887) moves them to WARN. They logged one local refusal each in 14 days.
- `email_service` pubsub handlers, when the reason is `GmailApiRateLimited`:
  - **backfill:** `handle_retryable_error` logged WARN "Retryable error listing threads / backfilling thread / message / attachment" (`error_handlers.rs:127/130/…`) before SQS redelivered the message. These now log at DEBUG.
  - **inbox_sync / gmail_ops:** these logged ERROR "Non-retryable error … The message will be deleted" after the operation had already been re-enqueued to the retry queue. For inbox_sync, it also fired for a Gmail notification that a later notification supersedes. Nothing is lost, so these now log at DEBUG.

The PR changes log levels only. It adds no tests and no dependencies.

## How it was found

_not recorded_

## Prevention

- `cargo test -p email_api_client --all-features`: 78 passed.
- `cargo test -p email_service`: 127 lib + 8 bin tests passed, run against a freshly migrated local MacroDB with `SQLX_OFFLINE` unset.
- `cargo clippy -p email_api_client -p email_service --all-features --tests`: no warnings in changed code. The one warning is in an existing test file.
- `just check`: OK.
- `cargo run -p xtask --locked -- deps --check`: up to date.
- **Merge with #7887** (head `d24ddbfc8d`), checked against current `main`:
  - `main` ← #7891 ← #7887: clean.
  - `main` ← #7887 ← #7891: clean.
  - The merged tree passes `cargo test -p email_api_client -p gmail_client --all-features` (78 + 42).


<div><a href="https://cursor.com/agents/bc-ed7eed64-e556-5536-9f9f-80ac3f98499d?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-ed7eed64-e556-5536-9f9f-80ac3f98499d&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

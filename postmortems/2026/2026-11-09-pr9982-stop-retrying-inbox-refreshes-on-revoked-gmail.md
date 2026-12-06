---
pr: 9982
title: "fix(email): stop retrying inbox refreshes on revoked Gmail grants"
date: 2026-11-09
area: "email"
crates:
  - "email"
  - "email_service"
paths:
  - "crates/email/src/domain/mailbox/health.rs"
  - "crates/email/src/domain/mailbox/health/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/outbound/inbox_health.rs"
  - "services/email_service/src/pubsub/link_manager/process.rs"
  - "services/email_service/src/pubsub/link_manager/process/test.rs"
severity: user-facing
source: enriched
---

# fix(email): stop retrying inbox refreshes on revoked Gmail grants

[#9982](https://github.com/macro-inc/macro/pull/9982), merged 2026-11-09.

## Symptom

A Gmail refresh stayed in flight for hours and the work-queue alert fired. The same revoked link could be enqueued again and retried to the dead-letter queue.

## Root cause

The watch used a cached token and retried its 401 without fetching a fresh token, which prevented the token source from recording reauthorization. Permanent token errors also returned retryable probe failures.

## Fix

`mailbox/health.rs` retries an unauthorized watch once with a fresh token and finishes when reauthorization is recorded. It retains retries for transient failures and for failed state writes. `link_manager/process.rs` caps refresh and health probes below the visibility timeout.

## How it was found

The work-queue alert and link logs showed persistent authorization failures with no rate-limit responses.

## Prevention

`crates/email/src/domain/mailbox/health/test.rs` and `services/email_service/src/pubsub/link_manager/process/test.rs` cover stale tokens, revoked grants, retry classification, and the probe timeout.

## Prior art

None found.

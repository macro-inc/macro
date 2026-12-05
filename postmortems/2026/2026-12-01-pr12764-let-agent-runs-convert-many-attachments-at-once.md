---
pr: 12764
title: "fix(email): let agent runs convert many attachments at once"
date: 2026-12-01
area: "email"
crates:
  - "email"
  - "email_api_client"
  - "email_e2e"
  - "email_service"
  - "sdk"
paths:
  - "crates/email/src/domain/draft_attachments.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/microsoft_gate.rs"
  - "crates/email_api_client/src/outbound/microsoft_gate/test.rs"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/src/stack/environment.rs"
  - "crates/email_e2e/tests/attachment_documents.rs"
  - "packages/sdk/src/entities/email/attachment.test.ts"
  - "packages/sdk/src/entities/email/attachment.ts"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api/email/drafts/attachment_error.rs"
  - "services/email_service/src/api/email/drafts/attachment_error/test.rs"
  - "services/email_service/src/composition/api.rs"
  - "services/email_service/src/outbound/attachment_access.rs"
  - "services/email_service/src/outbound/email_api/gmail_gate.rs"
  - "services/email_service/src/outbound/email_api/gmail_gate/test.rs"
  - "services/email_service/src/outbound/email_api/mod.rs"
  - "services/email_service/src/outbound/message_source.rs"
  - "services/email_service/src/pubsub/label_write_sim/wiring.rs"
severity: user-facing
source: enriched
---

# fix(email): let agent runs convert many attachments at once

[#12764](https://github.com/macro-inc/macro/pull/12764), merged 2026-12-01.

## Symptom

Parallel email attachment conversions could return HTTP 429 before reaching the mail provider.

## Root cause

The attachment service used a live mailbox budget that refused immediately when its concurrent slots filled. The SDK launched conversion requests in parallel.

## Fix

Give attachment reads a bounded queued live budget in both provider gates, reserving capacity for other live traffic. Bound SDK conversion concurrency and carry retry timing in rate-limit errors.

## How it was found

Concurrent attachment tests reproduced HTTP 429 with the original budget for both providers.

## Prevention

Add gate tests in `microsoft_gate/test.rs` and `gmail_gate/test.rs`, SDK conversion tests in `packages/sdk/src/entities/email/attachment.test.ts`, and end-to-end coverage in `email_e2e/tests/attachment_documents.rs`.

## Prior art

None found.

---
pr: 13327
title: "fix(email): let a reply name its target by the draft's local id"
date: 2026-12-03
area: "email"
crates:
  - "email"
  - "email_e2e"
  - "graphql_email"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt/reply_target_handle.rs"
  - "crates/email_e2e/tests/send_attempt.rs"
  - "crates/graphql_email/src/mutation.rs"
  - "docs/architecture/email.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(email): let a reply name its target by the draft's local id

[#13327](https://github.com/macro-inc/macro/pull/13327), merged 2026-12-03.

## Symptom

A reply composed while its target was still sending could fail with “referenced email message not found.” Saving such a reply could lose its text.

## Root cause

`resolve_client_handles` resolved the draft and thread but passed `replying_to_id` through, even when it was a caller-local draft handle.

## Fix

The resolver maps the reply target through `message_id_for_client_draft_id` for draft writes and send admission. The delivered message retains its draft binding, so delayed and offline replays resolve the same row.

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/email_pg_repo/test/send_attempt/reply_target_handle.rs` and `crates/email_e2e/tests/send_attempt.rs` add reply-target handle coverage.

## Prior art

None found.

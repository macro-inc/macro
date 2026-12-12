---
pr: 1308
title: "fix(email): constrain attachment claims to thread participants"
date: 2026-12-12
area: "email"
crates:
  - "email_db_client"
  - "email_core"
paths:
  - "crates/email/email_db_client/src/attachments/provider/upload.rs"
  - "crates/email/email_db_client/src/attachments/provider/upload/test.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/upsert_message.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/upsert_message/attachments.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/imports.rs"
severity: user-facing
source: written
---

# Constrain attachment claims to thread participants

[Pull request 1308](https://github.com/macro-inc/macro-internal/pull/1308)

## Symptom

Concurrent attachment imports exhausted temporary disk space on the database. Other services timed out waiting for connections.

## Root cause

The fallback tested whether anyone in one thread had received a sent message. PostgreSQL overestimated the number of thread participants and built a mailbox-wide recipient relation first. One custom plan scanned the global recipient table and spilled hash batches. Another materialized the mailbox’s sent history.

## Fix

Read each thread message’s recipients by message ID, skip the owner, and test each remaining participant’s history by contact ID. Scalar subqueries keep the sent check keyed by message ID. A ten-second transaction-local timeout rolls back a slow claim. Inbox sync uploads successful sibling claims and finishes the other message effects before redelivery retries a failed claim.

## How it was found

Recorded execution plans identified the recipient scan, materialization and temporary writes. Local measurements compared both prepared plan modes with a large mailbox and an overestimated thread.

## Prevention

A database regression test blocks a qualifying update and verifies timeout, rollback and reuse of the same connection. Inbox-sync tests exercise each sibling claim failing while the other uploads and the message remains eligible for redelivery.

## Prior art

- [Attachment claim optimization](https://github.com/macro-inc/macro/pull/5448) introduced the participant lookup. Its nested existence checks left the join order to the planner.
- [Lifecycle outbox claim timeout](https://github.com/macro-inc/macro/pull/14785) covered statement cancellation and plan changes with stale statistics.

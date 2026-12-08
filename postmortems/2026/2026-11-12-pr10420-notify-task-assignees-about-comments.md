---
pr: 10420
title: "fix(messages): notify task assignees about comments"
date: 2026-11-12
area: "messages"
crates:
  - "messages"
paths:
  - ".sqlx/query-5e6e9130a6b99b833808a04a9857050f68d498c0238339eefef9e2500a5b9d64.json"
  - "crates/messages/src/outbound/pg_discussion_context.rs"
  - "crates/messages/src/outbound/pg_message_repo/test.rs"
severity: user-facing
source: enriched
---

# fix(messages): notify task assignees about comments

[#10420](https://github.com/macro-inc/macro/pull/10420), merged 2026-11-12.

## Symptom

A comment on a task notified its owner but missed the assignees.

## Root cause

The discussion context query filtered assignee properties for `DOCUMENT`, while task
properties are stored as `TASK`. Its fixture used the same incorrect type.

## Fix

`crates/messages/src/outbound/pg_discussion_context.rs` queries task assignees from the
`TASK` rows. Discussion delivery can now include them in its existing deduplicated
audience.

## How it was found

_not recorded_

## Prevention

`crates/messages/src/outbound/pg_message_repo/test.rs` seeds the assignee property as
`TASK` to exercise the actual storage shape.

## Prior art

None found.

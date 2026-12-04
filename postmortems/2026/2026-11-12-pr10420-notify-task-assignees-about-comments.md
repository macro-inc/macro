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
source: backfilled
---

# fix(messages): notify task assignees about comments

[#10420](https://github.com/macro-inc/macro/pull/10420), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A comment on a task notified only the task's owner. Its assignees got nothing, although the discussion audience rules already include assignees.

The query that loads a task's assignees for discussion delivery filtered `entity_properties` on `entity_type = 'DOCUMENT'`, but task properties are written under `TASK` (every other task-property reader uses `TASK`). The assignee list was therefore always empty. Its test wrote the fixture as `DOCUMENT` too, so it passed.

Before and after, on a local stack (task with owner and two other assignees; a teammate and one assignee comment): https://claude.ai/artifact/AfwVeVNxcn4SzvY74ACSTr

MACRO-01a1cb95-f666-76fc-804f-5a96fc93d581

## Fix

- `crates/messages/src/outbound/pg_discussion_context.rs`: read task assignees from `TASK` property rows. The existing audience selection then notifies assignees, still skipping the comment's author and giving each user at most one notification per comment.
- `crates/messages/src/outbound/pg_message_repo/test.rs`: write the assignee fixture as `TASK`, matching how task properties are stored.
- `.sqlx`: regenerated entry for the changed query.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

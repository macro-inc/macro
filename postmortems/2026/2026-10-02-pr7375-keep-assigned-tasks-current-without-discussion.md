---
pr: 7375
title: "fix(agents): keep assigned tasks current without discussion noise"
date: 2026-10-02
area: "agents"
crates:
  - "agent_harness"
  - "agent_trigger"
paths:
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/model/session_origin.rs"
  - "crates/agent_harness/src/domain/notifications.rs"
  - "crates/agent_harness/src/domain/notifications/test.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/open.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/chat_reply.rs"
  - "crates/agent_harness/src/outbound/channel_announcer.rs"
  - "crates/agent_harness/src/testing/helpers/announcer.rs"
  - "crates/agent_trigger/src/domain/task_assignment.rs"
  - "crates/agent_trigger/src/domain/task_assignment/prompt.md"
  - "crates/agent_trigger/src/domain/task_assignment/test.rs"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: enriched
---

# fix(agents): keep assigned tasks current without discussion noise

[#7375](https://github.com/macro-inc/macro/pull/7375), merged 2026-10-02.

## Symptom

An assigned agent could copy its response into the task discussion instead of maintaining the task, and its persistent instructions could omit the assignment context.

## Root cause

The assignment path did not persist the original task guidance. Harness announcement and notification logic treated a chat agent's assignment announcement like a discussion reply.

## Fix

`task_assignment` carries the task reference and update guidance into session instructions. `SessionAnnouncement` uses a session link for assignments, and `notifications.rs` preserves completion and input notices when that link replaces automatic discussion answers.

## How it was found

_not recorded_

## Prevention

`crates/agent_trigger/src/domain/task_assignment/test.rs`, `crates/agent_harness/src/domain/notifications/test.rs`, and `crates/agent_harness/src/domain/service/test/chat_reply.rs` exercise assignment and discussion handling.

## Prior art

None found.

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
source: backfilled
---

# fix(agents): keep assigned tasks current without discussion noise

[#7375](https://github.com/macro-inc/macro/pull/7375), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Assigning an agent directly or through a project now keeps the original task reference and update guidance in the session's persistent instructions. Agents are told to maintain the task description and status as appropriate, and to leave discussion messages alone unless explicitly asked.

Assignment announcements link to the session without copying its answer into the discussion. Explicit discussion follow-ups still receive replies, and completion/input notifications remain enabled.

Validation: all CI jobs passed, including 828 backend tests, Rust format/Clippy, frontend typechecking, conventions, and generated SDK/docs checks. Locally, 468 Rust unit tests and `just check` passed. Browser verification has not been run.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

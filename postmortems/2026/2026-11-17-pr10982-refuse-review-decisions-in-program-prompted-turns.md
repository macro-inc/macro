---
pr: 10982
title: "fix(agents): refuse review decisions in program-prompted turns"
date: 2026-11-17
area: "agents"
crates:
  - "agent_code_mode"
  - "agent_egress"
  - "agent_harness"
  - "agent_session"
  - "code_execution"
paths:
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/src/domain/reviews/test.rs"
  - "crates/agent_code_mode/src/domain/ui_commands.rs"
  - "crates/agent_code_mode/src/domain/ui_commands/test.rs"
  - "crates/agent_egress/AGENTS.md"
  - "crates/agent_egress/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/queue.rs"
  - "crates/agent_harness/src/domain/queue/test.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/lifecycle.rs"
  - "crates/agent_harness/src/domain/service/open.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/chat_reply.rs"
  - "crates/agent_harness/src/domain/service/test/external_mcp.rs"
  - "crates/agent_harness/src/domain/service/test/external_replies.rs"
  - "crates/agent_harness/src/domain/service/test/followers.rs"
  - "crates/agent_harness/src/domain/service/test/idle_release.rs"
  - "crates/agent_harness/src/domain/service/test/permission_refresh.rs"
  - "crates/agent_harness/src/domain/service/test/quota.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_harness/src/domain/service/test/warm.rs"
  - "crates/agent_harness/src/domain/service/warm.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/control.rs"
  - "crates/agent_session/src/domain/control/test.rs"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/routines/service.rs"
  - "crates/agent_session/src/domain/routines/service/test.rs"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/agent_session/src/inbound/axum_router/test/owned_purge.rs"
  - "crates/agent_session/src/inbound/axum_router/test/tool_actions.rs"
  - "crates/agent_session/src/inbound/axum_router/test/user_cleanup.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test/queue.rs"
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): refuse review decisions in program-prompted turns

[#10982](https://github.com/macro-inc/macro/pull/10982), merged 2026-11-17.

## Symptom

Program-initiated turns could be treated as the account holder's direct approval for a review.

## Root cause

The harness marked program prompts and program-modified queued prompts as `PrompterKind::User`, including routine-driven turns.

## Fix

Carry a program prompter kind through the harness, queue, and review authorization. Require a user-prompted turn for `DecideReview`.

## How it was found

_not recorded_

## Prevention

`crates/agent_code_mode/src/domain/reviews/test.rs` verifies a program-prompted turn cannot decide a review while the owner can.

## Prior art

- [#10941](https://github.com/macro-inc/macro/pull/10941): It closed the related HTTP review decision authorization gap.

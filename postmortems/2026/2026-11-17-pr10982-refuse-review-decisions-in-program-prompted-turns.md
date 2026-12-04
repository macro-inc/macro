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
source: backfilled
---

# fix(agents): refuse review decisions in program-prompted turns

[#10982](https://github.com/macro-inc/macro/pull/10982), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

`DecideReview` lets the agent submit a review on the account holder's word in
chat: it requires the running turn's prompter to be `PrompterKind::User` and
that user. A program acting for the owner (an agent's code-mode run, or a
routine) could open such a turn itself:

- prompt the session through `POST /agent-sessions/{id}/control` or create a
  session with a first prompt, with the owner's credential;
- rewrite a prompt the owner had queued (`PUT` queued action), which kept the
  entry the owner's;
- or, for a routine's agent step, prompt through the routine service with the
  owner as actor.

Each turn was recorded as `PrompterKind::User` with the owner as prompter, so a
program could write "approve review X" and have the agent submit the review as
if the owner had said it. #10941 closed the HTTP decision routes; this closes
the in-chat path.

## Fix

```
ControlPrincipal::Program ─┐
routine agent step ────────┼─> ControlEvent.prompter = Program
program edits queued entry ┘         │
                                     v
DeliverAction / QueuedEntry / StoredQueuedAction (serde default: user)
                                     │  dispatch
                                     v
TurnPrompter { kind: Program, user: owner }   (turn_prompter_kind = 'program')
   acting_user() = owner   -> access, egress holds, standing approvals,
                              ui commands: unchanged
   DecideReview needs kind == User -> refused
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

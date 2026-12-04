---
pr: 7562
title: "fix(agent-harness): say when a tool call waits for the owner; never leave a chat reply spinning"
date: 2026-10-06
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
paths:
  - "Cargo.lock"
  - "crates/agent_harness/Cargo.toml"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/pending.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/queue.rs"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/lifecycle.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test/chat_reply.rs"
  - "crates/agent_harness/src/domain/service/test/quota.rs"
  - "crates/agent_harness/src/outbound/channel_announcer.rs"
  - "crates/agent_harness/src/outbound/channel_announcer/test.rs"
  - "crates/agent_harness/src/outbound/tool_approvals.rs"
  - "crates/agent_harness/src/outbound/tool_approvals/test.rs"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): say when a tool call waits for the owner; never leave a chat reply spinning

[#7562](https://github.com/macro-inc/macro/pull/7562), merged 2026-10-06.

## Symptom

When someone other than the session owner prompts a chat agent (`@macro`), tool calls that use the owner's access wait for the owner's approval (#7173). The thread had two problems:

1. **While a call waited, the reply just said "Thinking…"**. Nothing in the channel showed that it was waiting for the owner.
2. **After the owner approved, it stayed on "Thinking…" forever.** Dev session `01a10e3f-422e-7d47-9490-9c793f0d7ca4`: the owner approved `ListEntities` over their email, and the answer mentioned 10 of the owner's email threads. The harness's edit to the reply ran with the prompter's access. The message service refuses mentions of entities the sender can't open, so it returned `Forbidden` (`failed to resolve a turn's reply in its thread`, `channel_announcer.rs:325`). That failure was only logged.

## Root cause

_not recorded_

## Fix

- **Held calls reach the harness.** Approval frames are written with `record_frame`, which skips the session actor's fold, so no turn signal could carry them. Instead, `SessionToolApprovalAnnouncer` tells the harness whenever a call is held or settled, through a late-bound `HeldToolCallObserver` port. That sends `HarnessCommand::ToolApproval`, and `execute` routes it to the replica that manages the session, because that replica holds the in-flight turn.
- **The reply says what it is waiting on.** It reads ``Waiting for the session owner to allow `ListEntities`.`` (with `from Linear` added for connected apps). If several calls are held, it names the oldest. Once none are left, it goes back to "Thinking…". These edits don't notify anyone, since the owner already gets a notification from the hold.
- **An answer the thread may not carry points to the session instead.** If the answer edit is refused as `Forbidden`, the reply becomes: "My answer mentions things you can't open here, so it stays in the agent session." The access check stays as it is. Posting links to the owner's email in the channel is exactly what it is there to prevent.

Coding-agent chips already showed "Waiting for approval", so they're unchanged.

## How it was found

_not recorded_

## Prevention

`cargo test -p agent_harness`: all 389 pass. New tests:
- `held_tool_calls_are_told_in_the_thread_until_none_wait`: hold A, hold B, settle A, settle B, then the turn ends. The reply goes through: waiting on A, waiting on B, Thinking…, the answer.
- `a_held_call_settled_after_its_turn_changes_nothing`: covers a call released when its turn ends.
- `an_answer_the_thread_may_not_carry_points_at_the_session`: Lexical stubbed with wiremock, message service mocked. The first patch is refused `Forbidden`, and the pointer is patched in instead.
- Wording and notification policy for held calls, and that the announcer reports Held and then Settled to the harness.

`cargo check -p agent_harness_service --tests` and `just check` are clean.

**Not exercised end to end in a browser.** The live repro needs a second user prompting the owner's `@macro` session on a local stack.

## Prior art

_not recorded_

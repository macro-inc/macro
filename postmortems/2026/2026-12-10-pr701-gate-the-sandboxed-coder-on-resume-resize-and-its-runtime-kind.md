---
pr: 701
title: "fix(agent-harness): gate the sandboxed coder on resume, resize and its runtime kind"
date: 2026-12-10
area: "agent-harness"
crates:
  - "agent_harness_core"
paths:
  - "crates/ai/sessions/agent_harness/AGENTS.md"
  - "crates/ai/sessions/agent_harness/core/src/service/admission.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/deliver.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/lifecycle.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/open.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/queue.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test/chat_reply.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test/coding_preferences.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test/followers.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test/notifications.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test/quota.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/warm.rs"
  - "crates/ai/sessions/agent_harness/core/src/testing/bench.rs"
  - "postmortems/2026/2026-12-10-pr701-gate-the-sandboxed-coder-on-resume-resize-and-its-runtime-kind.md"
severity: user-facing
source: written
---

# fix(agent-harness): gate the sandboxed coder on resume, resize and its runtime kind

[#701](https://github.com/macro-inc/macro-internal/pull/701).

## Symptom

A sandboxed coder session owned outside Macro staff, opened before the open
gate existed, came back to life: a prompt, a notification wake or a sandbox
resize resumed or resized its sandbox. A trigger open of a coder bot whose id
is not the built-in coder id skipped the staff and allowance checks.

## Root cause

The staff check ran on open only. `reconnect` (`deliver.rs`, every resume) and
`apply_sandbox_size` (`lifecycle.rs`) called the container manager without
asking who owns the session, and the queue lets `DrainNotifications`,
`DispatchWaiting` and `SetSandboxSize` through without a staff check. The
trigger open path asked `admit_open` and the queue's `Open` gate about the bot
id (`AgentKind::of`, `for_session`) while it spawns `runtime.kind`, which the
deployment's configured coder bot gets whatever its id.

## Fix

One check, `hold_coder_to_staff`, beside `admit_open`: `reconnect` and
`apply_sandbox_size` ask it before any container call. `admit_open` takes the
kind the caller will spawn, and the queue's `Open` gate reads `runtime.kind`.
A refusal there is final, so nothing waits to be refused again: a new turn is
refused by the session owner at the queue's `Deliver` gate, a queued one is
refused and dropped at dispatch (`runtime_refusal`), and a wake's notification
batch is completed as a no-op instead of released for the next recovery tick.

## How it was found

Code reading of the resume and open paths after #664.

## Prevention

`a_coder_session_owned_outside_staff_is_not_resumed_for_a_prompt`,
`a_coder_session_owned_outside_staff_is_neither_resized_nor_resumed`,
`a_coder_session_owned_by_a_team_or_a_bot_is_never_resumed`,
`a_wake_never_resumes_a_coder_session_owned_outside_staff`,
`a_sandboxed_coder_runtime_is_gated_whatever_its_bot_id` and
`a_conversation_pinned_to_the_coder_runtime_is_gated_on_the_pinned_runtime`;
each fails with its check disabled. They also assert that nothing is left
queued or pending after a refusal. The test bench opens sandboxed coders as
staff.

## Prior art

- [#664](https://github.com/macro-inc/macro-internal/pull/664): put the staff
  check in `admit_open` for every open path; resume and resize were not open
  paths, and the check keyed on the bot id.
- [#7785](https://github.com/macro-inc/macro/pull/7785): dropped the staff gate
  on egress MCP proxying; the coder's gate stayed in the harness, on open only.

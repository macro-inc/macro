---
pr: 14284
title: "fix(agent-egress): run Macro's ExecuteCode when it carries the turn_id"
date: 2026-12-06
area: "agent-egress"
crates:
  - "agent_egress"
paths:
  - "crates/ai/teammates/agent_egress/core/src/service.rs"
  - "crates/ai/teammates/agent_egress/core/src/service/actor.rs"
  - "crates/ai/teammates/agent_egress/core/src/service/test.rs"
  - "crates/ai/teammates/agent_egress/core/src/service/test/actor.rs"
severity: user-facing
source: written
---

# fix(agent-egress): run Macro's ExecuteCode when it carries the turn_id

[#14284](https://github.com/macro-inc/macro/pull/14284), written 2026-12-06.

## Symptom

Coding agents on a user's own machine had `ExecuteCode` calls refused with
"unknown field `turn_id`, expected one of `source`, `revise`,
`timeout_ms`". No code ran; the model either retried without the field or
gave up.

## Root cause

A machine session is handed two MCP servers that both list `ExecuteCode`:
`macro_internal` (the session's, which requires `turn_id`) and `macro` (the
public server reached through the egress proxy, whose `ExecuteCode` refuses
unknown fields and takes no `turn_id`). Every prompt tells the model to send
its `turn_id` with ExecuteCode calls, without naming a server. A call to the
`macro` one that followed that instruction was refused.

## Fix

The egress proxy checks the `turn_id` of a `tools/call` to Macro's own
`ExecuteCode` against the turn the session last dispatched and drops it
before forwarding. A matching turn runs; any other turn (or none dispatched
yet) is answered "no longer active" without running, so a stale call does
nothing whichever server the model picks. A call without `turn_id` is
unchanged, and connected apps' tools keep their arguments untouched.

## How it was found

Production dispatch errors on the public MCP for agent callers, while looking
into agents on a paired machine failing.

## Prevention

`agent_egress` `service/test/actor.rs`:
`macro_execute_code_runs_without_the_active_turn_it_was_sent` (asker and owner
paths forward the call without `turn_id`),
`macro_execute_code_for_a_turn_that_is_not_active_never_runs`, and
`a_connected_apps_execute_code_keeps_its_turn_id`.

## Prior art

- [#12334](https://github.com/macro-inc/macro/pull/12334) postmortems/2026/2026-11-28-pr12334-give-executecode-s-acting-as-the-plain-role-enum.md: ExecuteCode's argument shape differed between the schemas the model saw, so first calls failed; keep what the model is told to send accepted everywhere it can send it.

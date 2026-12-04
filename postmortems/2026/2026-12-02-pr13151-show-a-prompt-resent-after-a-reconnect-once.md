---
pr: 13151
title: "fix(agent_fold): show a prompt resent after a reconnect once"
date: 2026-12-02
area: "agent_fold"
crates:
  - "agent_fold"
  - "agent_harness"
  - "agent_session"
  - "folds"
paths:
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_session/src/domain/action_history.rs"
  - "crates/agent_session/src/domain/action_history/test.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/src/domain/fold.rs"
  - "crates/folds/agent_fold/src/domain/fold/turn.rs"
  - "crates/folds/agent_fold/src/domain/ports.rs"
  - "crates/folds/agent_fold/src/domain/service.rs"
  - "crates/folds/agent_fold/src/domain/test/fold.rs"
severity: user-facing
source: backfilled
---

# fix(agent_fold): show a prompt resent after a reconnect once

[#13151](https://github.com/macro-inc/macro/pull/13151), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Agent sessions sometimes show the user's prompt twice.

## Fix

When a prompt's delivery to the runtime fails after it was logged, the harness requeues it and sends it again under the same action id, and the fold opened a new turn and user message for each send. The fold now reopens the unanswered turn a resent action id belongs to, and the harness and action history read that same turn (`turn_for_prompt`) so the turn they report is the one the reply lands in.

## How it was found

_not recorded_

## Prevention

Added fold tests for the production frame sequence (one user message, reply and `TurnEnded` in turn 0, `turn_for_prompt` returns 0 before the resend), a resend while the turn is open, after its answer, after another turn, and a reused per-connection runtime id; and an action-history test that a resent prompt runs in its first send's turn. `cargo test -p agent_fold` passes, and `cargo nextest run -p agent_session -p agent_harness --lib` passes (1212 tests) against a local database.

## Prior art

_not recorded_

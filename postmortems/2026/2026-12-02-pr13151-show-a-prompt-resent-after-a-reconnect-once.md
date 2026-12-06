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
source: enriched
---

# fix(agent_fold): show a prompt resent after a reconnect once

[#13151](https://github.com/macro-inc/macro/pull/13151), merged 2026-12-02.

## Symptom

Agent transcripts could show the same prompt twice after runtime reconnect.

## Root cause

The harness requeued an already logged action after delivery failed. The fold treated the retried action ID as another prompt and opened a second turn.

## Fix

Reopen the unanswered turn associated with the original action ID. Use `turn_for_prompt` in the harness and action history to report the turn the response will use.

## How it was found

A session's raw log and trace showed the server logging delivery before the reconnect.

## Prevention

Updated resend cases in `agent_fold/src/domain/test/fold.rs`, `agent_session/src/domain/service/test.rs`, and `domain/action_history/test.rs`.

## Prior art

None found.

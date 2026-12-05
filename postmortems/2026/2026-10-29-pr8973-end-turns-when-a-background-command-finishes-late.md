---
pr: 8973
title: "fix(codex-fold): end turns when a background command finishes late"
date: 2026-10-29
area: "codex-fold"
crates:
  - "agent_fold"
  - "claude_fold"
  - "codex_fold"
  - "coding_agent_worker"
  - "folds"
paths:
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/folds/README.md"
  - "crates/folds/agent_fold/src/domain/transcript.rs"
  - "crates/folds/claude_fold/src/test.rs"
  - "crates/folds/codex_fold/fixtures/background_command.jsonl"
  - "crates/folds/codex_fold/fixtures/conversation.jsonl"
  - "crates/folds/codex_fold/src/lib.rs"
  - "crates/folds/codex_fold/src/test.rs"
severity: user-facing
source: enriched
---

# fix(codex-fold): end turns when a background command finishes late

[#8973](https://github.com/macro-inc/macro/pull/8973), merged 2026-10-29.

## Symptom

A native Codex session could remain Working after its turn ended.

## Root cause

A background command could log a completion after the turn's end. The adapter forwarded it as a normal update, opening an unprompted fold turn with no matching end.

## Fix

Track open turns in `CodexLog` and label out-of-turn completions `LateUpdate`. In `herdr/acp_agent.rs`, close the late update's turn unless a prompt is waiting for its own completion, and handle late history during replay.

## How it was found

Codex rollout logs showed command completions after the event that closed their turn.

## Prevention

Add late completion coverage in `crates/folds/codex_fold/src/test.rs` and waiting-prompt coverage in `coding_agent_worker/src/herdr/acp_agent/test.rs`.

## Prior art

None found.

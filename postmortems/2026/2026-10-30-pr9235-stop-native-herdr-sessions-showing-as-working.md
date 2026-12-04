---
pr: 9235
title: "fix(macrod): stop native Herdr sessions showing as working after the turn ends"
date: 2026-10-30
area: "macrod"
crates:
  - "claude_fold"
  - "coding_agent_worker"
  - "folds"
paths:
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/folds/claude_fold/src/lib.rs"
  - "crates/folds/claude_fold/src/test.rs"
severity: user-facing
source: enriched
---

# fix(macrod): stop native Herdr sessions showing as working after the turn ends

[#9235](https://github.com/macro-inc/macro/pull/9235), merged 2026-10-30.

## Symptom

Native agent sessions could stay marked Working after the terminal agent became idle.

## Root cause

The transcript fold treated provider-generated user-role entries as new prompts. A terminal-initiated turn whose transcript never emitted an end lacked an idle-status fallback.

## Fix

`claude_fold` distinguishes typed prompts from transcript metadata and recognizes interrupts as cancellation. The Herdr adapter ends a local turn when idle status follows a quiet transcript interval.

## How it was found

Replaying 141 finished local transcripts left 20 turns open before the change.

## Prevention

`crates/folds/claude_fold/src/test.rs` and `crates/coding_agent_worker/src/herdr/acp_agent/test.rs` update transcript translation and idle-settlement coverage.

## Prior art

- [#8973](https://github.com/macro-inc/macro/pull/8973): Earlier native fold fix for turns left open by late command completion.

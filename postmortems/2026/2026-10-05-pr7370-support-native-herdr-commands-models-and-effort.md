---
pr: 7370
title: "fix(macrod): support native Herdr commands, models, and effort"
date: 2026-10-05
area: "macrod"
crates:
  - "agent_fold"
  - "claude_fold"
  - "codex_fold"
  - "coding_agent_worker"
  - "folds"
paths:
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/commands.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/commands/test.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/effort.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/effort/fixtures/herdr.sh"
  - "crates/coding_agent_worker/src/herdr/acp_agent/effort/fixtures/startup.sh"
  - "crates/coding_agent_worker/src/herdr/acp_agent/effort/test.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/models.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/models/fixtures/codex-after.txt"
  - "crates/coding_agent_worker/src/herdr/acp_agent/models/fixtures/codex-before.txt"
  - "crates/coding_agent_worker/src/herdr/acp_agent/models/fixtures/codex-effort.txt"
  - "crates/coding_agent_worker/src/herdr/acp_agent/models/fixtures/codex-model.txt"
  - "crates/coding_agent_worker/src/herdr/acp_agent/models/test.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/folds/agent_fold/src/domain/transcript.rs"
  - "crates/folds/claude_fold/fixtures/models.jsonl"
  - "crates/folds/claude_fold/src/lib.rs"
  - "crates/folds/claude_fold/src/snapshots/claude_fold__test__model_changes_snapshot.snap"
  - "crates/folds/claude_fold/src/test.rs"
  - "crates/folds/codex_fold/fixtures/models.jsonl"
  - "crates/folds/codex_fold/src/lib.rs"
  - "crates/folds/codex_fold/src/snapshots/codex_fold__test__model_changes_snapshot.snap"
  - "crates/folds/codex_fold/src/test.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(macrod): support native Herdr commands, models, and effort

[#7370](https://github.com/macro-inc/macro/pull/7370), merged 2026-10-05.

## Symptom

Native Herdr sessions showed no commands, rejected model changes after launch, and displayed the default model label.

## Root cause

_not recorded_

## Fix

Publish native commands when sessions open. Connect model and effort selection to the running native session with confirmation, and resolve model facts from the installed catalog, transcript, or live state.

## How it was found

_not recorded_

## Prevention

Update `crates/coding_agent_worker/src/herdr/acp_agent/commands/test.rs`, `models/test.rs`, and `effort/test.rs` for command and selection handling.

## Prior art

- [#7365](https://github.com/macro-inc/macro/pull/7365): It hardened controls on the same native session path.

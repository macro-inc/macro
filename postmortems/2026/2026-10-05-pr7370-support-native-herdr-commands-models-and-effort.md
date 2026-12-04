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
source: backfilled
---

# fix(macrod): support native Herdr commands, models, and effort

[#7370](https://github.com/macro-inc/macro/pull/7370), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Native Herdr sessions left Macro's command menu empty, rejected model changes after launch, and displayed `default` instead of the active model. This change advertises native controls and connects Macro's existing model/effort menu to the running native session, reporting success after native confirmation.

- Advertise `/compact`, `/init`, `/fast`, and `/effort` for both providers; Codex also offers `/ultrafast` and `/model`. Publish commands after successful new/load responses. Native speed controls and Claude effort commands acknowledge delivery without waiting for a model turn. Session-switching commands remain hidden.
- Change Claude models with `/model <id>`. For Codex, drive its native model/effort picker while checking session identity, state generation, and the unchanged expected screen before pressing keys. Unexpected dialogs and unconfirmed changes return errors. The native session remains interactive and is not restarted.
- Read Codex's installed model catalog; fold native model facts from Codex and Claude transcripts. Observe Codex's live footer for model and effort changes, including during load. Native metadata does not count as a turn or assistant output.
- Expose Codex's model-specific `reasoning_effort` ACP select setting (`thought_level`) for Macro's existing graphical menu. Return complete model/effort snapshots after confirmed changes. `/effort`, local Herdr changes, model changes, and reloads keep the same setting current. Effort is omitted until the native value and catalog choices are available. The first prompt reads native settings before submission, and retries a hidden startup footer during the active turn; it no longer waits for the first response to finish.
- Codex `/effort` reports the current value; explicit levels and `default` change it on the current model. Explicit `max`/`ultra` selections navigate the advanced picker. Ultra's `»` composer marker is recognized.

The graphical menu and generic configuration actions are already on main (#7154, #7158); macrod's existing raw ACP transport forwards them. This stack needs no additional frontend or transport changes.

Limits: command discovery is curated. Speed controls and Claude effort confirm delivery; Codex settings require native confirmation. Claude's active model becomes known from assistant records. Codex selection depends on recognized native screen layouts. Herdr has no atomic compare-and-send operation.

Stack: #7075 → #7361 → #7362 → #7363 → #7364 → #7365 → #7366 → this PR. Base: #7366. Wolf's branch is unchanged.

Validation:
- 162 worker tests, including graphical effort requests, complete configuration snapshots, slash/menu synchronization, local changes and reload, model-specific choices after model changes, and busy/unsupported/unconfirmed rejection. Prior validation passed 196 shared fold tests and 8 tests per native fold.
- Built macrod. Chromium exercised main's actual model/effort menu against the rebuilt ACP adapter, isolated Herdr, and Codex 0.15

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/7370)._

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

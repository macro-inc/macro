---
pr: 6584
title: "fix(cursor): survive a branch Cursor could not verify without losing the conversation"
date: 2026-09-18
area: "cursor"
crates:
  - "cursor_cloud_agents"
paths:
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/api/test.rs"
  - "crates/cursor_cloud_agents/src/api/wire.rs"
  - "crates/cursor_cloud_agents/src/domain/error.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "crates/cursor_cloud_agents/src/testing.rs"
severity: user-facing
source: backfilled
---

# fix(cursor): survive a branch Cursor could not verify without losing the conversation

[#6584](https://github.com/macro-inc/macro/pull/6584), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

Gab's `@cursor` session `01a0b16e-9409-7470-bb32-85da52815df9` failed at its first prompt with a `-32603 Internal error` carrying a raw rootcause report. Prod Datadog shows the cause: Cursor's `POST /v1/agents` answered

```
400 {"error":{"code":"validation_error","message":"Failed to verify existence of branch 'main' in repository macro-inc/macro. Please ensure the branch name is correct."}}
```

`main` exists and is the default branch. This is Cursor's GitHub-side verification flaking (documented as intermittent on their forum); the same key created a repo-backed agent 16 minutes later, and this was the only occurrence in prod in 7 days. Because Cursor files it under the generic `validation_error` code, `repository_is_inaccessible()` did not recognise it, so it fell through as a plain `PromptRejected` and the user saw the transport error verbatim.

The follow-up made it worse: Gab's next prompt ("what's the error?") re-ran the repository chooser, which correctly chose no repository for a question, and minted a bare agent whose only input was that question, so it could not see the original message or the error.

Two commits, both scoped to `crates/cursor_cloud_agents`.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

`cargo test -p cursor_cloud_agents --lib` — 177 passed (Nix shell, local Postgres for the crate's SQLx deps). `just check` OK; `cargo clippy --tests` clean for `cursor_cloud_agents`, `agent_harness`, `agent_harness_service` (one pre-existing `type_complexity` warning in `agent_harness` codex tests, untouched).

New/updated:
- `api/test.rs`, against a scripted multi-response stand-in server: retry-then-success (two 400s, then 200; three identical requests sent); exhaustion typed as `BranchUnverifiable { starting_ref: "main" }` with a user message naming ref and repo and no `Bad Request`/`api.rs`; unrelated `validation_error` asked exactly once; `repository_access` now also asserts `reason == Inaccessible`.
- `domain/service/test.rs::a_refused_create_keeps_its_repository_and_carries_the_prompt_forward`: refused create → follow-up prompt; asserts the chooser ran once, both creates target the same repo, the second create's prompt contains the refused prompt, the refusal text, and ends with the current prompt; and that once the agent exists a further prompt is a plain `CreateRun("thanks")`.

## Prior art

_not recorded_

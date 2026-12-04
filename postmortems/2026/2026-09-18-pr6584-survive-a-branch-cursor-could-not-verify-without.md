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
source: enriched
---

# fix(cursor): survive a branch Cursor could not verify without losing the conversation

[#6584](https://github.com/macro-inc/macro/pull/6584), merged 2026-09-18.

## Symptom

An initial coding-agent prompt could fail with an internal error when the provider could not verify the requested branch. A follow-up could start a new agent without the original context.

## Root cause

The branch verification response used a generic validation code and fell through to the untyped rejection path. A rejected create did not retain the repository choice and failed prompt for the next attempt.

## Fix

The provider client classifies the branch-verification error, retries it within a budget, and returns a typed failure if it persists. The session retains the repository, failed prompt, and refusal context for a follow-up create.

## How it was found

Production traces showed a branch verification rejection for an existing branch.

## Prevention

`cursor_cloud_agents/src/api/test.rs` covers retry success, exhaustion, and unrelated errors. `src/domain/service/test.rs` covers preserving repository and prompt across a rejected create.

## Prior art

None found.

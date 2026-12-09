---
pr: 6453
title: "fix(cursor): a restated final answer must not strand the session"
date: 2026-09-16
area: "cursor"
crates:
  - "cursor_cloud_agents"
paths:
  - "crates/cursor_cloud_agents/src/domain/journal.rs"
  - "crates/cursor_cloud_agents/src/domain/journal/test.rs"
severity: user-facing
source: enriched
---

# fix(cursor): a restated final answer must not strand the session

[#6453](https://github.com/macro-inc/macro/pull/6453), merged 2026-09-16.

## Symptom

Affected hosted agent sessions could no longer answer prompts because loading the session failed every time.

## Root cause

`ReplayMachine` required final text to extend streamed text exactly. When the final answer dropped an inline image, projection failed after the divergent terminal frame was already in the journal, so later loads failed at the same frame.

## Fix

In `cursor_cloud_agents/src/domain/journal.rs`, append the suffix when the terminal text extends the stream. Warn and retain the streamed answer when the terminal text restates it, allowing the journal to replay successfully.

## How it was found

Two failed runs were investigated by comparing journaled stream text to the terminal answer and finding a dropped inline image in both.

## Prevention

Add image-drop cases and `a_restatement_that_also_adds_text_keeps_the_streamed_answer` in `crates/cursor_cloud_agents/src/domain/journal/test.rs`.

## Prior art

- [#6434](https://github.com/macro-inc/macro/pull/6434): Earlier change to accept terminal frames and keep a stuck run from breaking its session.
- [#6233](https://github.com/macro-inc/macro/pull/6233): Introduced the replay and catch-up path affected by the journal failure.

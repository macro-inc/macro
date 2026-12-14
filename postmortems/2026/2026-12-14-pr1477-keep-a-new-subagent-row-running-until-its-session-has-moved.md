---
pr: 1477
title: "fix(agents): keep a new subagent row running until its session has moved"
date: 2026-12-14
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/tool/Delegate.tsx"
  - "apps/web/src/lib/core/agent-session/session-subagents.ts"
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.test.tsx"
  - "postmortems/2026/2026-12-14-pr1477-keep-a-new-subagent-row-running-until-its-session-has-moved.md"
severity: user-facing
source: written
---

# fix(agents): keep a new subagent row running until its session has moved

[#1477](https://github.com/macro-inc/macro-internal/pull/1477).

## Symptom

About five seconds after a Delegate call started, its row in the agent chat
flashed Done, went back to Running with its tool count, then said Done again.

## Root cause

Since #1448 the row's `isRunning` trusts the subagent session's turn and
activity, and falls back to the run list's status when neither has been
published. The harness infers a child's status from its folded history
(`infer_persisted_state`), and a child with no agent message yet reads as
`completed`, so the row said Done in the gap before the session's first
frame.

## Fix

`Delegate.tsx` treats a reported `completed` as the start gap while the
session has never been seen working and no summary has arrived, and keeps the
row running; a quiet run older than `DELEGATE_START_GAP_MS` (two minutes)
settles on its reported status so reloaded history still says Done.

## How it was found

A QA run of the agent chat after #1448, then code reading of the row and the
harness's run list.

## Prevention

Row tests in `MacroToolCall.test.tsx` seed the live run store with a
`completed` snapshot that has no summary and check the row stays running until
its session goes running then idle, and settles after the start window.

## Prior art

- #1448 (feat, no postmortem): made the row follow the subagent session's
  turn, which exposed this gap.
- #590 (open): settles terminal delegation cards that stay preparing; the
  opposite failure on the same row.
- 2026-11-12-pr9799: subagent rows did not consistently show a finished state.

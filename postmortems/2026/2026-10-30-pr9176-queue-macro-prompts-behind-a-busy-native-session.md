---
pr: 9176
title: "fix(macrod): queue Macro prompts behind a busy native session"
date: 2026-10-30
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/coding_agent_worker/src/herdr/controls.rs"
  - "crates/coding_agent_worker/src/herdr/controls/test.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): queue Macro prompts behind a busy native session

[#9176](https://github.com/macro-inc/macro/pull/9176), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

A prompt sent from Macro to a native Herdr session was rejected with "the native session is busy; finish its current turn in Herdr first" whenever the native agent was mid-turn. That covers a turn typed locally in Herdr, and a steer whose Esc had not landed yet. A transcript with activity that had not been relayed yet was rejected the same way. After a second Ctrl-C in Herdr, every send failed while background work was running: Claude Code sat on its "Exit and stop tasks / Stay" dialog, Herdr reported it as `blocked`, and every prompt was refused until someone answered the dialog in Herdr.

## Fix

- A Macro prompt for a busy native session now waits, the same way input typed into the TUI mid-turn does. macrod follows the running native turn until it ends: it keeps streaming, relays permission dialogs, and a Stop presses Esc and drops the prompt. Once the turn ends, macrod relays whatever is left in the transcript and types the prompt.
- If a waiting prompt finds Claude Code's exit confirmation, macrod checks the dialog is unchanged (same screen and same state generation) and presses Esc, which is the dialog's "Stay" answer.
- A new `macrod.herdr.prompt_wait` span records the session, how many native turns the prompt waited for, whether the exit dialog was dismissed, and the outcome.
- The README documents the queueing behavior.

Decisions made without asking:
- The queueing happens in macrod, not in the harness queue. The harness only knows about turns that Macro dispatched, so the adapter is the one place that can see a native turn. The fold already ignores `_session/turn_complete` while a prompt is pending, so the local turn's end does not close the Macro turn. The local turn's remaining output appears under the waiting Macro prompt.
- Only Claude's exit confirmation is answered automatically. Other unknown dialogs still need someone to answer them in Herdr.
- Out of scope: for a few seconds after Claude Code exits, Herdr still reports the agent as `done`. A prompt sent in that window is typed into the shell. Herdr then reports `agent_not_found`, and the existing resume path takes over.

Verified live against real Herdr and Claude Code (haiku):
- A Macro prompt sent during a 15 s local turn waited for it, then ran.
- After a second Ctrl-C left the exit dialog open, a Macro prompt dismissed it and ran in 1.4 s.

MACRO-01a1884f-0d4c-7dec-ba47-9eab6c1c408e: https://macro.com/app/task/01a1884f-0d4c-7dec-ba47-9eab6c1c408e
MACRO-01a1884f-0e0f-7270-a1cb-3cade277b293: https://macro.com/app/task/01a1884f-0e0f-7270-a1cb-3cade277b293
Macro tasks:
- MACRO-4325
- MACRO-4326

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 14827
title: "fix(macrod): queue a prompt sent before the last one was answered"
date: 2026-12-08
area: "macrod"
crates:
  - "macrod"
paths:
  - "crates/ai/teammates/macrod/README.md"
  - "crates/ai/teammates/macrod/src/herdr/acp_agent.rs"
  - "crates/ai/teammates/macrod/src/herdr/acp_agent/permission/test.rs"
  - "crates/ai/teammates/macrod/src/herdr/acp_agent/test.rs"
  - "postmortems/2026/2026-12-08-pr14827-queue-a-prompt-sent-before-the-last-was-answered.md"
severity: user-facing
source: written
---

# fix(macrod): queue a prompt sent before the last one was answered

[#14827](https://github.com/macro-inc/macro/pull/14827).

## Symptom

A Herdr-backed (Claude Code or Codex) session in Macro showed "An error was
encountered with your session" with the detail "a prompt is already in
progress", and later messages could fail the same way.

## Root cause

herdr-acp's request loop refused any `session/prompt` for a session whose
earlier Macro prompt had not been answered (`prompt_pending.swap(true)` →
`invalid_params`). That earlier prompt can stay unanswered for a long time: it
follows the native turn to its end, or waits behind a turn typed into the TUI.
Macro's side can still send the next prompt meanwhile, once it has lost that
turn (a session actor or replica restart forgets the in-flight turn and drains
its queue; the fold also lets a new prompt close the one before it). Every such
prompt failed until the old native turn ended.

## Fix

Each session now has a FIFO prompt gate. A prompt that arrives while another
Macro prompt is unanswered waits for it, then runs like one typed into the TUI
mid-turn. A Stop drops the waiting prompts with `prompt_not_delivered`, as it
already did for a prompt waiting on a native turn.

## How it was found

A user report with a screenshot of the error, traced to the only place the
string is produced (`herdr/acp_agent.rs`). Production logs were not reachable
from the investigating session, so the exact trigger on the backend side was
inferred from the harness queue and fold code rather than a trace.

## Prevention

`a_prompt_sent_before_the_last_one_was_answered_waits_for_it` and
`a_stop_drops_the_prompts_waiting_behind_the_running_one` in
`herdr/acp_agent/test.rs`.

## Prior art

- [#9176](https://github.com/macro-inc/macro/pull/9176): prompts to a busy native session were refused; queue them instead of rejecting.
- [#12896](https://github.com/macro-inc/macro/pull/12896): decide "turn running" from the transcript, not herdr status alone.
- [#9649](https://github.com/macro-inc/macro/pull/9649): a prompt stopped before delivery answers `prompt_not_delivered`, not cancelled.
- [#13151](https://github.com/macro-inc/macro/pull/13151): the harness can resend an unanswered prompt after a delivery failure.

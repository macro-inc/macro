---
pr: 11899
title: "fix(agents): let users type their own answer to an AskUser choice"
date: 2026-12-02
area: "agents"
crates:
  - "agent_inmem"
paths:
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
  - "crates/agent_inmem/src/domain/user_input.rs"
  - "crates/agent_inmem/src/inbound/ask_user.rs"
  - "docs/design/acp-elicitation.md"
severity: user-facing
source: backfilled
---

# fix(agents): let users type their own answer to an AskUser choice

[#11899](https://github.com/macro-inc/macro/pull/11899), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A question from Macro's own agent left the user no way to type an answer, so the session stayed blocked. Task: https://macro.com/app/task/01a20965-e305-768a-8d82-c5f21210ec8b Macro agent session: https://macro.com/app/agent/a0d87db3-6c04-5e4d-8a41-504133a6bea6

## Fix

`AskUser` questions with options now also send a free-text "Other" companion carrying the shared `_askUserQuestionCustomAnswer` marker, which the fold already collapses into the select's Other row with a text box, and the typed text becomes the answer. The tool description tells the model the box is always offered, so it stops adding "Other (I'll type it)" options that open nothing.

## How it was found

_not recorded_

## Prevention

New `agent_inmem` tests: the asked form, folded through `agent_fold`, is one required select with `customField` (a free-text question stays a plain text field), and an answer typed in the Other box is returned in place of the choice (a blank box falls back to the choice). The Other row and its text box are the existing web form, so no UI changed.

## Prior art

_not recorded_

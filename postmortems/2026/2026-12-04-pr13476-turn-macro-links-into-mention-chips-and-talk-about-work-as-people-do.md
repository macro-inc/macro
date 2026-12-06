---
pr: 13476
title: "fix(teammate): turn Macro links a teammate sends into mention chips, and talk about work as people do"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/macro.ts"
  - "packages/teammate/behavior/capabilities/calls/rules.md"
  - "packages/teammate/behavior/capabilities/chat/links.ts"
  - "packages/teammate/behavior/capabilities/chat/macro.ts"
  - "packages/teammate/behavior/capabilities/chat/test/links.test.ts"
  - "packages/teammate/behavior/capabilities/later/context.ts"
  - "packages/teammate/behavior/prompt/charter/macro.md"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
severity: user-facing
source: written
---

# fix(teammate): turn Macro links a teammate sends into mention chips, and talk about work as people do

[#13476](https://github.com/macro-inc/macro/pull/13476), merged 2026-12-04.

## Symptom

On a call a teammate narrated its machinery ("it's queued for after this
call", "the drawing task runs separately"), and messages could carry raw
links to Macro items instead of mention chips.

## Root cause

The call rules and the `hand_off` wording described work as runs and
queues, and nothing in the charter told the agent to talk about work in
people's terms. Text the agent sent went to Macro as written, so a link it
pasted stayed a link.

## Fix

The charter and the call rules say to talk about work the way a person
would, never about queues, jobs, runs or hand-offs, and to claim work only
once it was handed off. Messages, replies, a call's chat and job task
bodies and comments turn raw links to Macro items into mention chips
(`chat/links.ts` `mentionLinks`).

## How it was found

Reading a call's transcript and the teammate's DM on hosted dev.

## Prevention

`chat/test/links.test.ts` covers the link conversion; the prompt snapshots
show the wording.

## Prior art

#13584 made work handed off on a call run while the call goes on and say its
updates on the call; this PR's own call-news path was dropped in its favour.

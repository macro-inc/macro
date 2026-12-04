---
pr: 10833
title: "fix(channel_bots): leave replies to a client's comment to that client"
date: 2026-11-16
area: "channel_bots"
crates:
  - "channel_bots"
paths:
  - "crates/channel_bots/AGENTS.md"
  - "crates/channel_bots/src/domain/trigger_detector.rs"
  - "crates/channel_bots/src/domain/trigger_detector/tests.rs"
severity: user-facing
source: backfilled
---

# fix(channel_bots): leave replies to a client's comment to that client

[#10833](https://github.com/macro-inc/macro/pull/10833), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

An agent that comments on a task through an MCP client posts as Macro AI's bot, with the client's name in `triggered_via`. The inferred trigger in `channel_bots` counted that post as Macro AI's own message, so replying to the agent's comment made Macro AI answer in its place.

## Fix

- `transcript_message` treats a Macro AI bot post that carries `triggered_via` as the client's: it no longer makes the thread a Macro AI thread, and the classifier sees it under the client's name.
- A reply to such a comment infers no Macro AI response. Mentioning Macro explicitly still invokes it.
- Tests cover the reply, the transcript labels once Macro has also answered, and the explicit mention.

The comment's author is an external client process, so Macro has no session to forward the reply into; the author's client sees it when it reads the discussion. Posts made with an API key carry no client name and still count as Macro AI's.

MACRO-01a1db0b-e4ed-7b6a-b818-6e957cec1688

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/channel_bots/src/domain/trigger_detector/tests.rs`

## Prior art

_not recorded_

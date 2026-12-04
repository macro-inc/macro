---
pr: 8379
title: "fix(channels): make a teammate always offer to share items it links"
date: 2026-10-20
area: "channels"
crates:
  - "channel_bots"
  - "prompt"
paths:
  - "crates/channel_bots/src/outbound/agent_loop_responder.rs"
  - "crates/prompt/src/channel_mention.rs"
severity: user-facing
source: backfilled
---

# fix(channels): make a teammate always offer to share items it links

[#8379](https://github.com/macro-inc/macro/pull/8379), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

`@macro` in a channel often creates a doc (or event, form, …) and links it without asking "Do you want me to share this with the members of the channel?", so the channel can't open it. The rule from #7851 was there, but it asked the model to judge whether the channel "may not already be able to open" the item — it usually guessed yes, especially for things it just made — and it sat in the middle of the system prompt, ahead of the full tool prompt.

## Fix

- `crates/prompt/src/channel_mention.rs`: rewrote the rule as its own section with no judgment call. Any linked item gets the question as the last line, the reason is stated (linking doesn't grant access), the "just created it" case is named, there are two explicit exceptions, and a check runs before every reply. The follow-up yes → `ShareWithChannel` → "Okay." flow is unchanged.
- `crates/channel_bots/src/outbound/agent_loop_responder.rs`: the channel prompt now goes after the tool prompt, so these rules are the last thing the model reads.
- Test asserts the "just created" wording.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

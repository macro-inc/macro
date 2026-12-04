---
pr: 7812
title: "fix(agent): opener never says the assistant can't see the user's data"
date: 2026-10-08
area: "agent"
crates:
  - "agent_inmem"
paths:
  - "crates/agent_inmem/src/outbound/rig_engine/opener.rs"
severity: user-facing
source: enriched
---

# fix(agent): opener never says the assistant can't see the user's data

[#7812](https://github.com/macro-inc/macro/pull/7812), merged 2026-10-08.

## Symptom

The chat opener could say it could not see activity or email even when the session had tools to look it up.

## Root cause

`crates/agent_inmem/src/outbound/rig_engine/opener.rs` did not explain the main assistant's workspace tool access in the opener's direction-setting instructions.

## Fix

The opener prompt explains the available workspace surfaces and gives acknowledgment examples in its output format. The main assistant can then follow through using its tools.

## How it was found

Sample calls reproduced access-denial openers for activity, email, and calendar requests.

## Prevention

No new regression test added.

## Prior art

- [#7795](https://github.com/macro-inc/macro/pull/7795): Initial opener change that this prompt adjustment follows up.

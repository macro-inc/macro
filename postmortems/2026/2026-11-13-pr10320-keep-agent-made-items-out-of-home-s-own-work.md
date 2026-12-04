---
pr: 10320
title: "fix(work-feed): keep agent-made items out of Home's own work"
date: 2026-11-13
area: "work-feed"
crates:
  - "bot_id"
  - "soup"
paths:
  - "Cargo.lock"
  - "crates/bot_id/src/lib.rs"
  - "crates/soup/Cargo.toml"
  - "crates/soup/src/outbound/pg_soup_repo/attention.rs"
  - "docs/agent-guide/home.md"
severity: user-facing
source: backfilled
---

# fix(work-feed): keep agent-made items out of Home's own work

[#10320](https://github.com/macro-inc/macro/pull/10320), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

When an agent session creates a task or a document for someone, the item showed up in that person's Home feed as something they had just made. An agent's later edit to an item the person had worked on also moved that item to the top of Home.

Home's work feed treats the viewer's "own work" as any non-view row in `activity_events` whose subject is the viewer. Agent writes are recorded with the person as the subject, so they counted. The rows still identify the agent: the actor is the session's bot, and code-mode writes also carry an `agent_correlation_id` that maps to the agent session.

## Fix

```
activity_events row (subject = viewer)      Home own work
person as actor, no correlation              yes
system bot as actor (signup content)         yes
other bot as actor (agents, imports)         no (was yes)
agent_correlation_id set, any actor          no (was yes)
```

A notification still brings an agent-made item into Home, as for any other item. The agent session's own row stays in Home. Signup's starter documents and support channel are written by the system bot acting for the new account, and they stay in Home as before.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

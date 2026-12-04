---
pr: 11921
title: "fix(routines): tell replies apart in channel message events"
date: 2026-11-24
area: "routines"
crates:
  - "agent_harness_service"
  - "routine_program"
  - "scheduled_action"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/routine_program/AGENTS.md"
  - "crates/routine_program/src/code_steps.md"
  - "crates/routine_program/src/contract.rs"
  - "crates/scheduled_action/src/outbound/event_content.rs"
  - "crates/scheduled_action/src/outbound/event_content/test.rs"
  - "services/agent_harness_service/src/routine_code/test.rs"
severity: user-facing
source: backfilled
---

# fix(routines): tell replies apart in channel message events

[#11921](https://github.com/macro-inc/macro/pull/11921), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

A routine's channel message event fills `item.message.thread_id` with the
thread's root on every message, top-level posts included (`unwrap_or(message.id)`
in `message_json`). Everywhere else in Macro `thread_id` names the post a reply
belongs to and is absent on a top-level post. So code that says "skip the
message if it has a `thread_id`" skips every message. The drafter writes
exactly that when asked to act on new posts and ignore replies: on main, a
routine drafted from "make a task for each new top-level post in a channel,
ignore replies" made no task for a top-level post.

## Fix

```
                 top-level post        reply
before  thread_id   own id           root id      (never empty: can't tell them apart)
after   is_reply    false            true
        root_id     own id           root id      (the messages domain's name)
        thread_id   own id           root id      (kept, deprecated, undocumented)
```

`STEP_CONTEXT` now types the message, so the checker catches a field that
doesn't exist (`message.isReply`, `message.parent_id`).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

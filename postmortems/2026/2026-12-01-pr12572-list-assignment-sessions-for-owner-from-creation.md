---
pr: 12572
title: "fix(agent-sessions): list assignment sessions for owner from creation"
date: 2026-12-01
area: "agent-sessions"
crates:
  - "agent_session"
  - "notification_service"
  - "soup"
paths:
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/model/test.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test/follower.rs"
  - "crates/soup/AGENTS.md"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/notifications.md"
  - "services/notification_service/src/ping/test/delivered.rs"
severity: user-facing
source: backfilled
---

# fix(agent-sessions): list assignment sessions for owner from creation

[#12572](https://github.com/macro-inc/macro/pull/12572), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

When an agent is added to a task's Assignees, or a task joins a Project and takes its agents, Macro opens a session for it in the task's Discussion. That session started `hidden`, like every session started from a thread, and became listed for a person only once they prompted it from the session itself. Until then its owner, the person who made the assignment:

- did not see it in Home or the Agents list,
- did not get its turn-end and waiting notifications in the Notifications inbox or the notified and working feeds,
- could not be pinged about it: `macro.notifications.send` skipped them as `not_listed`.

Task: https://macro.com/app/task/01a22e51-3e34-7308-9609-ac3f0434f796

## Fix

```
assignment ─▶ create session (Standalone, thread = task discussion)
              ├─ visibility = hidden           (unchanged)
              └─ origin task_assigned / project_inherited
                   └─▶ agent_session_follower(owner)   same transaction
Soup broad lists, notified/work feeds, ping check: hidden ⇒ followers only
```

The owner follows the session from the moment it exists. Visibility stays `hidden`, so nobody else's lists change, and following never grants access: the owner already holds the session's owner grant.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

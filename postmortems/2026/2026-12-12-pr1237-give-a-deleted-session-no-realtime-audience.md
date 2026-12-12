---
pr: 1237
title: "fix(agent-sessions): give a deleted session no realtime audience"
date: 2026-12-12
area: "agent-sessions"
crates:
  - "agent_session"
paths:
  - "crates/ai/sessions/agent_session/core/src/audience.rs"
  - "crates/ai/sessions/agent_session/core/src/audience/test.rs"
  - "postmortems/2026/2026-12-12-pr1237-give-a-deleted-session-no-realtime-audience.md"
severity: internal
source: written
---

# fix(agent-sessions): give a deleted session no realtime audience

[#1237](https://github.com/macro-inc/macro-internal/pull/1237).

## Symptom

`failed to deliver agent session realtime event` logged at ERROR for
`queue_changed` and `turn_updated` (about 880 a week on dev), each one also
logged by the gateway publisher's instrumented span: two errors per event.

## Root cause

`AuthorizedSessionAudience::viewers` loaded the session with `repo.get(id)?`.
Events queued in `OrderedAsyncRealtime` for a session that is deleted before
they are delivered hit NotFound, which the publisher and the dispatcher both
logged as a delivery failure.

## Fix

A missing session has no viewers: `viewers` returns an empty list on
`AgentSessionError::NotFound`, so publishers return early without sending or
logging. Other repository errors still fail.

## How it was found

Error logs on dev, traced to the audience lookup by reading the code.

## Prevention

Unit test `audience::test::a_deleted_session_has_no_viewers` covers a session
the repository doesn't have.

## Prior art

No earlier fix of this path. The viewer loop below the lookup already treated
an access check's NotFound as "not a viewer"; the session lookup lacked the
same treatment.

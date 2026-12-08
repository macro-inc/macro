---
pr: 14341
title: "fix(routines): fail a run on an offline machine at once instead of a 504"
date: 2026-12-06
area: "routines"
crates:
  - "agent_session_core"
  - "agent_session_inbound"
  - "harnesses_outbound"
  - "scheduled_action_core"
  - "scheduled_action_inbound"
  - "agent_harness_service"
paths:
  - "crates/ai/sessions/agent_session/core/src/ports.rs"
  - "crates/ai/sessions/agent_session/core/src/routines.rs"
  - "crates/ai/sessions/agent_session/core/src/routines/models.rs"
  - "crates/ai/sessions/agent_session/core/src/routines/service.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router.rs"
  - "crates/ai/cloud_agents/harnesses/outbound/src/pg_harness_repo.rs"
  - "crates/ai/routines/scheduled_action/core/src/target_runner.rs"
  - "crates/ai/routines/scheduled_action/inbound/src/axum_router.rs"
  - "services/agent_harness_service/src/external_session_requests.rs"
  - "services/agent_harness_service/src/routine_sessions.rs"
severity: user-facing
source: written
---

# fix(routines): fail a run on an offline machine at once instead of a 504

[#14341](https://github.com/macro-inc/macro/pull/14341).

## Symptom

Every run of a routine whose agent runs on its owner's own machine failed
while that machine was offline. Preparing the run's session answered 504 after
30 s, then the scheduler's status and stop calls answered 500, and the run
failed with "routine session operation failed".

## Root cause

Preparing a session on an agent's own runtime publishes a request and polls
for the session the runtime creates, for up to 180 s: the wait made for a
person in the composer. The scheduler gives preparing 30 s (then over an
internal HTTP route, in-process since #14747, with the same bound), so a
runtime that never answered was always cut off by that bound, never refused
by the wait. Nothing looked at whether the machine was connected first. The
session was then never created, and status and stop mapped "no such session"
to the catch-all 500.

## Fix

A routine's run reads the bot's harness presence by the same rule as the
harness list and is refused at once, without publishing, when the harness is
offline. Preparing a routine's run on its owner's own runtime has 25 s from
the moment it starts, under the scheduler's 30 s bound (checked at compile
time): the persona lookup, the presence check, the publish and the wait all
come out of it. The runtime request carries that same deadline, so it
refuses on the same tick that would cut it off and sends nothing once it has
passed. Past it the run fails as uncertain, so the scheduler stops whatever
was made. A managed sandbox keeps the scheduler's own bound. The composer,
an agent's dispatch and a draft keep asking an offline-looking daemon,
which replays missed requests when it reconnects, and keep their 180 s.
Status and stop report `session_not_found` for a session that was never
made (404 on the routine API), and the runner treats stopping one as done.
The wait has its own span with the session, bot, presence and outcome.

## How it was found

Production alerts on the routine prepare route's 504s and the status and stop
500s that followed them, traced to the session request's wait.

## Prevention

Broker tests cover an offline harness (a routine is refused at once with
nothing published; someone waiting is still asked), a connected one, a silent
one, a slow publish and a read that outlasts the deadline (all refused at the
caller's deadline, the last with nothing published), a caller cut off at the
same deadline (it hears the refusal) and an unbound bot. Service tests pin
which callers refuse and hold a routine's run to its budget whether the
time goes on a slow lookup or a late answer, leaving managed sandboxes and
other callers alone. Service and runner tests pin `session_not_found` and the
runner's stop. A compile-time assertion keeps the routine budget under the
scheduler's bound.

## Prior art

- #10510 fix(agent-harness): warn when a runtime never opens a requested session — added the 180 s wait's warning this change keeps.
- #10597 fix(webhook): deliver composer session requests to team-shared runtimes — added the runtime-user lookup this change extends with presence.
- #9872, #11543 fix(harnesses) / fix(agent_harness_service): the lease-based presence rule this change reuses.
- #14170 fix(hosted_runtimes): skip a computer whose daemon is disconnected in the rollout — the same check-presence-first pattern elsewhere.

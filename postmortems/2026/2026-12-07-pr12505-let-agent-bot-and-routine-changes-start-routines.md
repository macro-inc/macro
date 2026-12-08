---
pr: 12505
title: "fix(routines): let agent, bot and routine changes start routines"
date: 2026-12-07
area: "routines"
crates:
  - "scheduled_action_core"
  - "scheduled_action_outbound"
  - "messages_core"
  - "messages_outbound"
paths:
  - "crates/ai/routines/scheduled_action/core/src/event_trigger.rs"
  - "crates/ai/routines/scheduled_action/core/src/event_runs.rs"
  - "crates/ai/routines/scheduled_action/core/src/event_runs/admission.rs"
  - "crates/ai/routines/scheduled_action/outbound/src/pg_event_run_repo.rs"
  - "crates/comms/messages/core/src/events.rs"
  - "crates/comms/messages/outbound/src/broker.rs"
  - "apps/docs/product/routines.mdx"
  - "apps/docs/concepts/event-system.mdx"
severity: user-facing
source: written
---

# fix(routines): let agent, bot and routine changes start routines

[#12505](https://github.com/macro-inc/macro/pull/12505), opened 2026-11-30.

## Symptom

An agent's post that @mentioned someone, a task an agent created, a document
an agent edited or a label an agent added never started anyone's routines,
though the same change by a person did. Routines built on what agents and
other routines produce (triage reports, generated tasks) never ran.

## Root cause

`IncomingEvent::normalize` refused every event not authored by a person
(`require_human`: bot actors, `on_behalf_of`, `triggered_by`, `automated`
labels) and every event stamped with any routine's `routine_id`. Those were
the only loop guards, so they were blunt: no agent or routine output could
start any routine.

## Fix

Normalization now takes any Macro account's change (people, agents, bots);
guests, call participants and unattributed changes still start nothing. The
loop guards moved to admission, per routine: a routine's own stamped writes
never start it, an agent working for a routine's owner never starts the
owner's routines, and automated changes start one routine at most 20 times an
hour. An agent's silent placeholder post waits for its finished reply
(`completed_reply`), which counts as the post; its streaming edits count as
nothing. Message facts now carry `silent` and, on attachments, `triggered_by`.

## How it was found

Mentions by the built-in agent produced notifications but no routine run;
admission rejected them as `UnsafeAttribution`.

## Prevention

Normalization tests for every trigger with a bot, a bot working for someone
and a bot working for the owner; admission tests for the own-routine and
owner's-agent guards and the run budget; a repository test for the bounded
recent-run count; an integration test that a routine's agent-step outputs
don't restart it.

## Prior art

- [#9981](https://github.com/macro-inc/macro/pull/9981): code steps writing as the owner added the `routine_id` stamp, which refused every routine's write; this narrows it to the writing routine.
- [#12063](https://github.com/macro-inc/macro/pull/12063): label triggers refused `automated` labels outright; now only the owner's own agent's labels are kept from the owner's routines.

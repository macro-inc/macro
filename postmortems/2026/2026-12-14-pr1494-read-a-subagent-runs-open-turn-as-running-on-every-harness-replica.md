---
pr: 1494
title: "fix(agents): read a subagent run's open turn as running on every harness replica"
date: 2026-12-14
area: "agents"
crates:
  - "agent_session"
paths:
  - "crates/ai/sessions/agent_session/core/src/subagent_runs.rs"
  - "crates/ai/sessions/agent_session/core/src/subagent_runs/test.rs"
  - "postmortems/2026/2026-12-14-pr1494-read-a-subagent-runs-open-turn-as-running-on-every-harness-replica.md"
severity: user-facing
source: written
---

# fix(agents): read a subagent run's open turn as running on every harness replica

[#1494](https://github.com/macro-inc/macro-internal/pull/1494).

## Symptom

A Delegate row in the agent chat said Done a few seconds into a run that was
still working, went back to Running with its tool count, then said Done again,
sometimes more than once. #1477's start-gap guard did not help, because the row
had already seen the session working.

## Root cause

The harness service runs two replicas, and only the replica running a child
holds its live record. The web polls the run list every 1.5 s; when the other
replica answered, `SubagentRunService::list` fell back to
`infer_persisted_state`, which read an agent reply with no stop reason (and an
empty history) as `completed`. The poll alternated between the two answers.

## Fix

`infer_persisted_state` takes the folded log's `TurnState`: an open turn
(starting, running, stopping, blocked) is `running`, or `needs_input` when it
waits on a question, and has no `finished_at`. Settled turns keep the old
reading.

## How it was found

A QA row recorder on dev (100 ms sampling of each row's status) after #1477,
then reading `list` and the harness's ECS `desiredCount`.

## Prevention

`a_run_another_replica_is_running_lists_as_running_until_its_turn_ends` lists a
child from its stored log mid-turn and after `end_turn`.

## Prior art

- 2026-12-14-pr1477: held the row running before the session first moved;
  blamed the same log fallback but only covered the start gap.
- #1448: made the row follow the subagent session's turn, which exposed this.

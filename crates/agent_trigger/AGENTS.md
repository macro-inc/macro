# agent_trigger

Decides whether a posted channel message, task assignment or project assignment starts an
agent session, and assembles that session's prompt context. Hosts: `agent_trigger_service`
and `agent_harness`'s `trigger_router`. Running the session → `agent_harness`; session
state → `agent_session`.

## Recipes

- Add a trigger source: `src/domain/sources.rs` → `src/domain/service.rs` →
  `src/domain/context.rs` if it needs new context; also teach it to `crates/webhook`
  ingestion and the SSE fan-out, or it is silently dropped.
- Change implicit-reply detection: `src/outbound/jev_judge.rs` (one yes/no question per
  live agent in the thread) → `src/outbound/lexical_explicit_reply_extractor.rs`.

## Checks

- `cargo test -p agent_trigger`

## Gotchas

- `NewAgentSessionEvent::origin` says what opened the session
  (`trigger_context::TriggerOrigin`); attachments travel on each `ContextMessage`.
- The judge's transcript names people and labels agents `agent N (name)`
  (`thread_window::render_transcript`); raw sender ids never reach it.
- Every judged message records `agent.trigger.inferred.*` on the `evaluate` span; search
  those to tune `ADDRESSED_THRESHOLD`.
- Implicit replies need `TYPESAFE_API_KEY` in the host; without it only mentions and
  explicit replies reach agents.
- Attributed bot messages (`MessagePostedMetadata::invoking_user`) trigger like human
  ones; the hop limit (`messages::domain::agent_hops`) is the loop guard and runs before
  any routing or judge call. Unattributed bot posts trigger nothing, and a bot never
  targets its own bot's session.
- `FanoutGuard::attribute` (`src/domain/fanout.rs`) resolves an agent's assignment to the
  session it acted from through `agent_correlation`; unresolved stays
  `Lineage::Unattributed` (span `agent.fanout.lineage`).
- `FanoutGuard::admit` refuses task-assignment sessions only in chains rooted at an agent
  teammate and past `MAX_FANOUT_DEPTH`; the refusal is the agent's reply in the task's
  discussion (span `agent.fanout.admit_depth`).
- A task's agent is its Agent property (`SystemPropertyKey::Agent`), never Assignees:
  setting it starts the agent (`TaskAssignment`); replacing or clearing it stops the old
  agent's running assignment session (`task_agent::ReplacedAgentStopper`, sent to the
  harness as the session's owner). An assignment starts only if the task's Agent still
  names the agent when it is read (`TaskBrief::names_agent`): a clear written before then
  had no session to stop.
- A task joining a project takes the project's Agent only when its own is empty
  (`PropertiesService::inherit_project_agent`), under the moving invocation only when that
  invocation is in a teammate's chain (`FanoutGuard::teammate_invocation`).

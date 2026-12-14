# agent_trigger

Decides whether a posted channel message, task assignment or project assignment starts an
agent session, and assembles that session's prompt context. Hosts: `agent_trigger_service`
and `agent_harness`'s `trigger_router`. Running the session → `agent_harness`; session
state → `agent_session`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Recipes

- Add a trigger source: `core/src/sources.rs` → `core/src/service.rs` →
  `core/src/context.rs` if it needs new context; also teach it to `crates/integrations/webhook`
  ingestion and the SSE fan-out, or it is silently dropped.
- Change implicit-reply detection: `outbound/src/jev_judge.rs` (one yes/no question per
  live agent in the thread) → `outbound/src/lexical_explicit_reply_extractor.rs`.

## Checks

- `just rust-test -p agent_trigger_core -p agent_trigger_outbound`

## Gotchas

- Treat project-inheritance validation, dependency denials, and blocked-completion refusals as terminal; propagate dependency contention and infrastructure failures for retry.

- `NewAgentSessionEvent::origin` says what opened the session
  (`trigger_context::TriggerOrigin`); attachments travel on each `ContextMessage`.
- The judge's transcript names people and labels agents `agent N (name)`
  (`thread_window::render_transcript`); raw sender ids never reach it.
- Every judged message records `agent.trigger.inferred.*` on the `evaluate` span; search
  those to tune `ADDRESSED_THRESHOLD`.
- Implicit replies need `TYPESAFE_API_KEY` in the host; without it only mentions and
  explicit replies reach agents.
- Attributed bot messages (`MessagePostedMetadata::invoking_user`) trigger like human
  ones; the hop limit (`messages_core::agent_hops`) is the loop guard and runs before
  any routing or judge call. Unattributed bot posts trigger nothing, and a bot never
  targets its own bot's session.
- `FanoutGuard::attribute` (`core/src/fanout.rs`) resolves an agent's assignment to the
  session it acted from through `agent_correlation`; unresolved stays
  `Lineage::Unattributed` (span `agent.fanout.lineage`).
- `FanoutGuard::admit` refuses task-assignment sessions only in chains rooted at an agent
  teammate and past `MAX_FANOUT_DEPTH`; the refusal is the agent's reply in the task's
  discussion (span `agent.fanout.admit_depth`).
- A task joining a project inherits the project's agent only when it has no agent of its
  own (`properties`' `inherit_project_agent_assignees`); a project's own Assignees change
  touches no task, and removing or replacing an agent never stops a session.
- A task joining a project inherits under the moving invocation only when that
  invocation is in a teammate's chain (`FanoutGuard::teammate_invocation`).

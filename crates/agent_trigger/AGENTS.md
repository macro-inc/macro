# agent_trigger

## What it is

Part of agent sessions: decides whether a posted channel message, task
assignment or project assignment should start an agent session, and
assembles the prompt context (thread history, people, discussion) for the
session that results.

## Start here

- `src/domain/service.rs`: evaluating one posted message: mention
  detection, admission and dispatch.
- `src/domain/sources.rs`: the trigger sources (explicit mention, implicit
  reply, task and project assignment).
- `src/domain/broker_events.rs`: the events; `NewAgentSessionEvent::origin`
  says what opened the session (`trigger_context::TriggerOrigin`).
- `src/domain/context.rs`: prompt context; attachments travel on each
  `ContextMessage`.
- `src/domain/fanout.rs`: fan-out guards for agent teammates' chains.
- `src/outbound/jev_judge.rs`: the implicit-trigger judge, one yes/no
  question per live agent in the thread.

## Scope

- Owns: trigger detection, admission and prompt-context assembly for every
  trigger source.
- Not here: running the session → `agent_harness`; session state →
  `agent_session`.

## Boundaries

- Depends on: `agent_session`, `ai_billing` (`admission` feature),
  `messages`, `bots`, `jev` (`outbound`).
- Used by: `agent_trigger_service` (primary host) and `agent_harness` (its
  `trigger_router`).

## Recipes

- Add a trigger source: `src/domain/sources.rs` → `src/domain/service.rs` →
  `src/domain/context.rs` if it needs new context; also teach it to
  `crates/webhook` ingestion and the SSE fan-out, or it is silently dropped.
- Change implicit-reply detection: `src/outbound/jev_judge.rs` →
  `src/outbound/lexical_explicit_reply_extractor.rs`.

## Checks

- `cargo test -p agent_trigger`

## Gotchas

- The judge's transcript names people and labels agents `agent N (name)`
  (`thread_window::render_transcript`); raw sender ids never reach it.
- Every judged message records `agent.trigger.inferred.*` on the `evaluate`
  span; search those to tune `ADDRESSED_THRESHOLD`.
- Implicit replies need `TYPESAFE_API_KEY` in the host; without it only
  mentions and explicit replies reach agents.
- Attributed bot messages (`MessagePostedMetadata::invoking_user`) trigger
  like human ones; the hop limit (`messages::domain::agent_hops`) is the loop
  guard and runs before any routing or judge call. Unattributed bot posts
  trigger nothing, and a bot never targets its own bot's session.
- `FanoutGuard::attribute` resolves an agent's assignment to the session it
  acted from through `agent_correlation`; unresolved stays
  `Lineage::Unattributed` (span `agent.fanout.lineage`).
- `FanoutGuard::admit` refuses task-assignment sessions only in chains rooted
  at an agent teammate and past `MAX_FANOUT_DEPTH`; the refusal is the
  agent's reply in the task's discussion (span `agent.fanout.admit_depth`).
- A task joining a project inherits its agents under the moving invocation
  only when that invocation is in a teammate's chain
  (`FanoutGuard::teammate_invocation`).

## Related

- `.agents/rules/rust/architecture.md`, `crates/agent_session/AGENTS.md`

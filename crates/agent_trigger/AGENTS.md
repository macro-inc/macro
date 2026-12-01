# agent_trigger

## What it is

Part of agent sessions: decides whether a posted channel message, task
assignment, or project assignment should start an agent session, and
assembles the prompt context (thread history, people, discussion) for the
session that results.

## Start here

- `src/domain/service.rs`: orchestration for evaluating one posted message
  — mention detection, admission, and dispatch.
- `src/domain/sources.rs`: the trigger sources (explicit mention, implicit
  reply, task/project assignment).
- `src/domain/broker_events.rs`: the events, and `NewAgentSessionEvent::origin`,
  which says what opened the session (`trigger_context::TriggerOrigin`). Only `New`
  events tell it: a runtime already has the sessions it is following up in.
- `src/domain/context.rs`: structured context assembled for the agent
  prompt (thread history, people, discussion). Message attachments travel on
  each `ContextMessage` so the prompt XML and ACP file links can see files
  that were not on the mentioning message.
- `src/domain/task_assignment.rs` / `src/domain/project_assignment.rs`:
  non-message trigger paths.
- `src/domain/fanout.rs`: fan-out guards for sessions an agent's action
  opens: which session it acted from, and how deep a chain may go.
- `src/outbound/jev_judge.rs`: the Jev implicit-trigger judge — one yes/no
  question per live agent in the thread; the domain routes to the single
  agent at or above the threshold. The transcript names people and labels
  agents `agent N (name)` (`thread_window::render_transcript`); raw sender ids
  never reach the judge.

## Scope

- Owns: trigger detection/admission and prompt-context assembly for all
  trigger sources.
- Not here: running the agent session once triggered → `agent_harness`;
  session state → `agent_session`.

## Boundaries

- Depends on: `agent_session`, `ai_billing` (admission, `admission`
  feature), `messages`, `bots`, `jev` (`outbound`).
- Used by: `agent_trigger_service` (its primary host) and `agent_harness`
  (routes triggers it receives via `agent_harness`'s `trigger_router`).

## Recipes

- Add a trigger source: `src/domain/sources.rs` → `src/domain/service.rs`
  (admission + dispatch) → `src/domain/context.rs` if it needs new context.
- Change implicit-reply detection: `src/outbound/jev_judge.rs` →
  `src/outbound/lexical_explicit_reply_extractor.rs`.

## Checks

- `cargo test -p agent_trigger` (`SQLX_OFFLINE` unset).

## Gotchas

- Every judged message records `agent.trigger.inferred.*` (outcome,
  probabilities, top probability, threshold, routed bot) on the `evaluate`
  span and logs one `agent trigger judged an unmentioned message` info event;
  search those to count inferred replies or tune `ADDRESSED_THRESHOLD`. An
  inferred follow-up carries the judge's confidence in its `FollowUpContext`.
- Implicit replies need `TYPESAFE_API_KEY` in the host (`agent_trigger_service`,
  `agent_harness_service`); while it is unset only mentions and explicit
  replies reach agents. Image captions still use the fast vision model,
  since Jev reads text only.
- A new trigger variant must also be taught to `crates/webhook` ingestion
  and the SSE fan-out, or it will be silently dropped end to end.
- Attributed bot messages (`MessagePostedMetadata::invoking_user`) trigger
  exactly like human ones: explicit, reply-target and inferred. The agent hop
  limit (`messages::domain::agent_hops`) is the loop guard and runs before any
  routing or judge call; a bot's message never targets its own bot's session.
  Unattributed bot posts trigger nothing.
- A task joining a project inherits the project's agents under the agent
  invocation that moved it (the envelope's `agent_correlation_id`, scoped with
  `agent_correlation::context::scope`), so the assignment event it publishes,
  and the session that starts, still name the agent's session.
- An assignment an agent made names the session it acted from
  (`domain/fanout.rs`, `attribute`): the event's invocation is looked up with
  `SessionLineageRepo`, and the origin's `Lineage::Unattributed` becomes
  `Lineage::Session`. An invocation that names no recorded session stays
  unattributed. The `agent.fanout.lineage` span says which.
- `FanoutGuard` also refuses a task assignment's session (direct or handed
  down by a project) deeper in an agent chain than `MAX_FANOUT_DEPTH` (2: a
  person's request, the sessions its agent starts, and the sessions those
  start), the same in every host. Sessions an agent's mention or a dispatch
  opens are not guarded yet. A person's or a
  routine's action is depth 0 and an unattributed agent's is 1, so only a
  recorded chain is ever refused. The refusal is the agent's reply in the
  task's discussion, under the id the session's discussion would have had; no
  session starts. Search `agent.fanout.outcome:refused_depth` on the
  `agent.fanout.admit_depth` span.

## Related

- Rules: `.agents/rules/rust/architecture.md`

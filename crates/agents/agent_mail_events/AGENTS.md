# agent_mail_events

## What it is

Kafka event models for the `macro.agent_mail` topic: facts about an agent
teammate's own mailbox, addressed to that agent's account (`mail.received`).

## Scope

- Owns: `AgentMailTopicEvent` and its metadata, keyed by the addressed agent.
- Not here: noticing mail, the outbox and publishing → `crates/agents/agent_mailbox`
  (hosted by email_service); webhook and SSE delivery → `crates/integrations/webhook`.

## Boundaries

- Depends on: `macro_event_broker_core`, `macro_event_topics`, `macro_user_id`.
- Used by: `agent_mailbox`, `webhook`.

## Checks

- `cargo test -p agent_mail_events --all-features`

## Gotchas

- `event_type` names are public webhook event names; renaming one breaks
  SDK and webhook consumers.
- Events carry ids, never mail content: sender, subject and body are
  untrusted and stay in the mailbox. The routing `recipient_user_id` is
  stripped before webhook delivery.

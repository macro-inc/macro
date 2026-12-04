# agent_mail_events

## What it is

Kafka event models for the `macro.agent_mail` topic: facts about an agent
teammate's own mailbox, keyed by that agent's account: `mail.received` for the
agent, and `mail.changed`, a hint for the web app's live view of the mailbox
(index entries created, changed or removed).

## Scope

- Owns: `AgentMailTopicEvent` and its metadata, keyed by the addressed agent,
  and `AgentMailWebhookEvent`, the agent-facing events webhooks publish.
- Not here: noticing mail, the outbox and publishing → `crates/agents/agent_mailbox`
  (hosted by email_service); webhook and SSE delivery → `crates/integrations/webhook`;
  the live fan-out of hints → `crates/agents/agent_mail_realtime`.

## Boundaries

- Depends on: `macro_event_broker_core`, `macro_event_topics`, `macro_user_id`.
- Used by: `agent_mailbox`, `webhook`, `agent_mail_realtime`.

## Checks

- `cargo test -p agent_mail_events --all-features`

## Gotchas

- `event_type` names are public webhook event names; renaming one breaks
  SDK and webhook consumers.
- Events carry ids, never mail content: sender, subject and body are
  untrusted and stay in the mailbox. The routing `recipient_user_id` is
  stripped before webhook delivery.
- `mail.changed` never reaches the agent: the webhook crate skips it, and
  `AgentMailWebhookEvent` (published under the name `AgentMailTopicEvent`)
  leaves it out, so the SDK's specs don't list it. A variant added for the
  agent goes in both enums; keep their text the same as the specs'.
- Adding a variant is additive (`SCHEMA_VERSION` stays): older consumers log
  a record they can't decode and skip it.

# agent_mail_events

Kafka event models for the `macro.agent_mail` topic, keyed by the addressed
agent's account: `mail.received` for the agent, and `mail.changed`, a hint for
the web app's live view of the mailbox (index entries created, changed or
removed). Noticing and publishing mail is `crates/ai/teammates/agent_mailbox`; who receives
each event outside Macro is its `EventAccess` in `src/events.rs`, delivered by
`crates/integrations/webhook` and `crates/platform/events/event_stream`; live fan-out is `crates/ai/teammates/agent_mail_realtime`.

## Gotchas

- `event_type` names are public webhook event names; renaming one breaks
  SDK and webhook consumers.
- Events carry ids, never mail content: sender, subject and body are
  untrusted and stay in the mailbox. The routing `recipient_user_id` is
  stripped before webhook delivery.
- `mail.changed` never reaches the agent: its access is `Internal`, and the
  public projection `AgentMailPublicEvent` (published under the name
  `AgentMailTopicEvent`) leaves it out, so the SDK's specs don't list it. A
  variant added for the agent goes in both enums; keep their text the same as
  the specs'.
- Adding a variant is additive (`SCHEMA_VERSION` stays): older consumers log
  a record they can't decode and skip it.

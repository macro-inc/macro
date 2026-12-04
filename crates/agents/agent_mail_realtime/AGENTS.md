# agent_mail_realtime

## What it is

Part of agent teammates: keeps the team admins' view of an agent's mailbox
live in the web app. It consumes `macro.agent_mail` hints (`mail.changed`
and `mail.received`, message ids only) and fans them out to this process's
GraphQL subscribers, keyed by agent. No composition root; starts no tasks
itself.

## Start here

- `core/src/lib.rs`: `AgentMailRealtime` (`run` distributes, `subscribe` per
  agent through the object-safe `MailHints`), `MailHint`, and the
  `MailHintConsumer` port.
- `inbound/src/lib.rs`: `AgentMailTopicConsumer`, ungrouped,
  from the end of every partition, committing nothing.

## Scope

- Owns: local fan-out of agent mail hints.
- Not here: what a hint means for a subscriber → `crates/graphql/graphql_team_agent_mail`
  (`teamAgentMailUpdates` re-reads each id through `team_agents`' oversight);
  publishing → `crates/agents/agent_mailbox` (`MailChanges`, `MailEvents`); the event
  types → `crates/agents/agent_mail_events`.

## Boundaries

- Depends on: `agent_mail_events`, `broadcast`; the inbound layer adds
  `kafka_util`, `macro_event_broker`, `rdkafka`.
- Used by: `document_storage_service` (consumer task, `agent_mail_realtime_inbound`),
  `graphql_team_agent_mail` (`MailHints`, `agent_mail_realtime_core` only).

## Checks

- `cargo test -p agent_mail_realtime_core -p agent_mail_realtime_inbound`

## Gotchas

- Hints grant nothing and carry no mail content; never widen them. A
  subscriber that falls behind is closed and must re-read the mailbox, as
  after any resubscribe.
- A record that does not decode is skipped with a warning, so an event added
  to the topic later never stops older processes' hints.
- `run` returns after five failed receives in a row; DSS restarts it.

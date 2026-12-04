# agent_mail_realtime

Keeps the team admins' view of an agent's mailbox live in the web app: it
consumes `macro.agent_mail` hints (`mail.changed` and `mail.received`, message
ids only) and fans them out to this process's GraphQL subscribers, keyed by
agent. It starts no tasks itself; DSS runs the consumer, and
`crates/graphql/graphql_team_agent_mail` re-reads each id through `team_agents`'
oversight before a subscriber sees it. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md).

## Gotchas

- Hints grant nothing and carry no mail content; never widen them. A
  subscriber that falls behind is closed and must re-read the mailbox, as
  after any resubscribe.
- The Kafka consumer (`kafka` feature) is ungrouped, reads from the end of
  every partition and commits nothing.
- A record that does not decode is skipped with a warning, so an event added
  to the topic later never stops older processes' hints.
- `run` returns after five failed receives in a row; DSS restarts it.

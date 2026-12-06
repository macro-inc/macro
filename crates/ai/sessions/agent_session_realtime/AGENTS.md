# agent_session_realtime

Fans out newly appended agent session log frames from the harness' Redis
Stream (`agent_session_log:v1`) to GraphQL subscribers, so an open session view
updates live. `complete_graph`'s `agentSessionLogAppended` is its only consumer;
the host starts every task. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- A subscriber that falls 16 runs behind (a wake's `session/load` replay is a
  burst) is closed, and its GraphQL stream ends with an error. That is the
  contract, not a fault: the web watch
  (`apps/web/src/lib/queries/agent-session/log.ts`) reopens the subscription
  and refetches the log. A client that does not reopen hears nothing more.

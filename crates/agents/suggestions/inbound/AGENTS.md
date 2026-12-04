# suggestions_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`suggestions`](../AGENTS.md).

## Map

- `kafka_consumer`: Resolves suggestions from the events that end them: the person's own sent email or posted message, a deleted i…
- `router`: The suggestions routes: the person's feed and what they, or their own agent, do with a suggestion, and the too…
- `run_consumer`: Moves background runs along from their sessions' lifecycle events (`macro.agent_session_lifecycle`): a turn se…
- `swagger`: The routes' OpenAPI, merged into the spec of the service that serves them.

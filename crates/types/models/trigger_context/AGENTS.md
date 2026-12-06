# trigger_context

Plain data for why an agent was called, shared by whatever calls an agent, the runtimes
that serve it and the service that composes its prompt; plain so the self-hosted daemon can
carry it without the producers' dependencies.

- `TriggerContext` (`src/lib.rs`): the account written for the agent. It carries content,
  and is absent when it could not be read.
- `TriggerOrigin` (`src/origin.rs`): what opened a session. References only, known from the
  source event alone, and stored in `agent_session_source`.

Not here: rendering a context into a prompt (`services/lexical_service`), storing an origin
(`agent_session`), or deciding that an agent should run (`agent_trigger`).

## Recipes

- Add an origin: a `TriggerOrigin` variant → its producer → `source_columns` in
  `crates/ai/sessions/agent_session/outbound/src/postgres/source.rs` → the table's constraints. Hold
  only references to users and entities, and only fields that path always has.

## Gotchas

- Runtimes are not rolled with a deploy, so new fields default on decode, and an origin
  this build does not know decodes as `Unknown`.

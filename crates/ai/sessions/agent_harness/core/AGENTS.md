# agent_harness_core

The domain: models, ports and services. No I/O. Family guide: [`agent_harness`](../AGENTS.md).

## Map

- `app_connections`: Continuing a session once its owner connects the app it waited on.
- `capability_discovery`: Fresh ACP capability discovery without creating an agent session.
- `conversation_turns`: Durable admission and execution records for the channel messages an agent answers in its conversation.
- `conversations`: Agent conversations in channels: who may prompt them, and their sessions.
- `error`: Harness domain errors.
- `external_replies`: Join an external runtime's turn with its independently delivered thread reply.
- `fanout`: How many sessions in one agent teammate's chain may run a turn at once.
- `model`: Commands and values used by the harness domain.
- `notifications`: Which lifecycle facts become notifications for people, and for whom.
- `owner_wakes`: Whose authority a system wake caused by the owner's own click runs with.
- `pending`: A shared record of sessions with a command admitted but not yet resolved, consulted by container managers' idl…
- `ports`: Outbound capabilities required by the harness domain.
- `presenter`: Which channel messages an agent's reply is shown through.
- `queue`: The per-session queue of turn-occupying actions awaiting their turn.
- also: `runtime_closed`, `runtime_registry`, `sandbox`, `service`, `trigger_router`, `codex`, `mode_choice`, `model_load`, `repository_choice`, `repository_selection`

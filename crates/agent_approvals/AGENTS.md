# agent_approvals

## What it is

Agent teammates' approval requests: before a dangerous action (a payment,
sending money, deleting data, an irreversible submit, sharing a secret,
posting publicly, accepting terms) an agent asks the people in a channel it is
in; an addressed person approves or declines on the request's card in the
channel; the agent spends an approval once, right before acting. Hosted by
document_storage_service.

## How it works

1. `POST /agent-approvals/agent/requests` (agent's own user API key): admitted through
   `team_agents` (`ApprovalAgents`), agent and addressees must be in the
   channel (`ApprovalChannels`; naming nobody asks the responsible human).
   One open request per agent, channel, danger and purpose (partial unique
   index); the request and its `created` outbox row commit together.
2. The outbox (`agent_approval_request_events`) is published to
   `macro.agent_approvals` by DSS every 2 s; the activity consumer turns
   `created` into an `AgentRequested` row in the channel's timeline.
3. `POST /agent-requests/approvals/{id}/approve|decline` (session): only addressed people still
   in the channel; commits the answer and its `answered` event, which the
   webhook stream delivers to the asking agent only.
4. `POST /agent-approvals/agent/requests/{id}/use {danger}`: spends an approved, unexpired,
   unused approval for the same danger, once (`used_at`); anything else is a
   typed 409.

## Start here

- `src/domain/service.rs`: every policy decision.
- `src/domain/models.rs`: wire shapes, lifetimes and limits.
- `src/outbound/postgres.rs`: the atomic open, answer and use statements.

## Scope

- Owns: approval requests, answers, single use, and their outbox.
- Not here: event models → `crates/agent_approval_events`; the channel card
  row → `crates/channels` (`ingest_agent_approval_event`); agent wake-up →
  `crates/webhook`; agent admission → `crates/team_agents`.

## Checks

- `cargo test -p agent_approvals` (the postgres tests need a live database,
  `SQLX_OFFLINE` unset).

## Gotchas

- `purpose` is the agent's untrusted text: shown quoted, never logged or
  traced. Span ids, danger and outcome only; user ids are emails, never record
  them.
- `expires_at` (1 hour) bounds both answering and using an approval.
- The card's state comes from `GET /agent-requests/approvals/{id}`; the activity row only
  carries the frozen ask.

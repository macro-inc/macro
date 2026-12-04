# graphql_team_agent_mail

## What it is

Part of agent teammates: the GraphQL inbound adapter for an agent's mailbox
as its team's admins see it beside the agent's DM, for the web app's
normalized cache. Mail content is untrusted; it never goes in a span field or
a log.

## Start here

- `src/context.rs`: `TeamAgentMailGraphqlContext`, which erases
  `team_agents`' `TeamAgentOversight`, and `TeamAgentMailAuthorizer`, which
  mints the viewer's team-admin receipt (`user_team_receipt`). A viewer with
  no admin receipt reads nothing.
- `src/query.rs`: `resolve_team_agent_mailbox` and
  `resolve_team_agent_mail_message`, composed as
  `GraphqlUser.teamAgentMailbox(agentId)` and
  `GraphqlUser.teamAgentMailMessage(id)` in `complete_graph`.
- `src/subscription.rs`: `TeamAgentMailSubscriptionRoot`
  (`teamAgentMailUpdates(agentId)`, merged into `CompleteSubscriptionRoot`):
  admission through the mailbox read, then each `agent_mail_realtime` hint's
  ids re-read as the viewer into `TeamAgentMailUpdate`s (the message, or a
  `GraphqlCacheDeletion` for one gone). One `team_agent_mail.realtime.deliver`
  span per hint, with the masked agent id and counts.
- `src/objects.rs`: `TeamAgentMailbox` (entity keyed by the agent's user id)
  with its embedded setup and `messages(after)` pages from the mailbox index,
  and `TeamAgentMailMessage` (entity keyed by an opaque agent-and-message
  id). `textBody` reads the index entry and `htmlBody`/`replylessHtmlBody`
  the provider, each once, only when selected.

## Scope

- Owns: GraphQL types, the viewer reads and the live updates.
- Not here: admission and the mailbox reads → `crates/agents/team_agents`
  (`crates/agents/team_agents/core/src/oversight.rs`,
  `crates/agents/team_agents/outbound/src/email_service_mail.rs`); the index and
  the provider → `crates/agents/agent_mailbox`.

## Boundaries

- Depends on: `team_agents` (domain), `entity_access` (receipts),
  `agent_mail_realtime` (`MailHints`, without Kafka).
- Used by: `complete_graph`, `document_storage_service` (request data:
  the context and `TeamAgentMailHints`, for HTTP and websocket alike).

## Checks

- `cargo test -p graphql_team_agent_mail`
- `cargo test -p complete_graph --lib sdl`

## Gotchas

- Every read goes through `TeamAgentOversight` with an admin receipt; a
  member, another team's admin, an agent outside the rollout, and a message
  that is gone all read `null`, never an error.
- A queued, sending or failed send has no provider message: its HTML is
  `null` without a read.
- A queued send's id changes when it goes out: it is a new message, and the
  subscription answers the queued one with a deletion.
- Hints are not replayed: a client subscribes, then reads the mailbox, and
  reads it again after every resubscribe. A subscriber who can no longer see
  the mailbox gets `NOT_FOUND` (not retryable) and the stream ends; a failed
  read or a subscriber that fell behind gets a retryable `UNAVAILABLE`.

# graphql_team_agent_mail

GraphQL adapter for an agent teammate's mailbox as its team's admins see it beside the
agent's DM: `GraphqlUser.teamAgentMailbox(agentId)`, `teamAgentMailMessage(id)` and the
`teamAgentMailUpdates(agentId)` subscription, composed in `complete_graph`. Admission
and mailbox reads → `crates/ai/teammates/team_agents` (`domain/oversight.rs`); the index and the
provider → `crates/ai/teammates/agent_mailbox`.

## Checks

- `just rust-test -p graphql_team_agent_mail`; `just rust-test -p complete_graph --lib sdl`.

## Gotchas

- Mail content is untrusted; it never goes in a span field or a log. Spans carry the
  masked agent id and counts.
- Every read goes through `TeamAgentOversight` with the viewer's team-admin receipt
  (`user_team_receipt`); a member, another team's admin, an agent outside the rollout,
  and a message that is gone all read `null`, never an error.
- `textBody` reads the index entry and `htmlBody`/`replylessHtmlBody` the provider, each
  once, only when selected. A queued, sending or failed send has no provider message:
  its HTML is `null` without a read.
- A queued send's id changes when it goes out: it is a new message, and the subscription
  answers the queued one with a `GraphqlCacheDeletion`.
- The subscription admits through the mailbox read, then re-reads each
  `agent_mail_realtime` hint's ids as the viewer. Hints are not replayed: a client
  subscribes, then reads the mailbox, and reads it again after every resubscribe.
- A subscriber who can no longer see the mailbox gets `NOT_FOUND` (not retryable) and
  the stream ends; a failed read or a subscriber that fell behind gets a retryable
  `UNAVAILABLE`.

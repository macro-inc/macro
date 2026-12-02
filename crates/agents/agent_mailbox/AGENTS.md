# agent_mailbox

## What it is

Part of agent teammates: an email inbox and address of its own for each agent
account, made the first time the agent uses it, which the agent reads, sends
and replies from through routes that take no mailbox id. Mail is hosted by a
provider (deadsimple.email for now) behind the provider-neutral `MailProvider`
port. Design: `docs/design/agent-mailboxes.md`.

## Start here

- `core/src/service.rs`: creating the mailbox on first use, the agent's reads
  and sends, and release.
- `core/src/ports.rs`: `MailProvider` (one server-side key),
  `AgentMailboxRepository`, `AgentDirectory`, `TeammatesRollout` (the
  agent's creator's `enable-agent-teammates`, `outbound/rollout.rs`; off
  answers `not_an_agent`, release is never gated).
- `inbound/src/axum_router.rs`: agent routes (`/email/agent-mailbox`) and the
  internal release route (`DELETE /internal/agent-mailboxes/user/{agent}`).
- `inbound/src/wire.rs`: route bodies and error codes.

## Scope

- Owns: `agent_mailboxes`, `agent_mailbox_sends`, the provider adapter.
- Not here: when an agent is removed → `crates/agents/team_agents` (calls release
  through authentication_service's `outbound/agent_mailboxes.rs`); the fake
  provider → `crates/testing/agent_mailbox_fake_vendor`.

## Boundaries

- Hosted by `email_service` (`composition/agent_mailboxes.rs`).
- Release is called by authentication_service on agent removal (best effort)
  and account deletion (retried).

## Checks

- `cargo test -p agent_mailbox --all-features` (`SQLX_OFFLINE` unset, migrated DB).

## Gotchas

- The mailbox is always the caller's own row. Never add a route or tool that
  takes a mailbox id; the service checks the mailbox the provider reports for
  every message it returns, since the one server key could read any mailbox.
- Every create attempt uses the row's `create_key` as the provider idempotency
  key and records the provider mailbox as soon as it exists. A release deletes
  the row only as it read it (`delete_unchanged`) and goes round again if a
  create recorded one meanwhile; a create that finds the row gone deletes what
  it made. Keep both halves.
- Provider idempotency keys come from `provider_key(mailbox, operation)`;
  never send the agent's key raw.
- Provider content (headers, injection scores, webhooks) never authorizes anything.
- A `401`/`402`/`403` from the provider is `KeyRefused` (a deployment fault, answered 500); the adapter never pays. A `409`
  on create is `AddressTaken` only for a code in `ADDRESS_TAKEN_CODES`
  (`address_taken`, the fake's); the provider documents none, so add one only
  once it is confirmed. Every other conflict is retried under the same key.
- Display names are an allowlist (letters, digits, spaces, `. - ' ( ) &`),
  never a denylist: they become the From phrase. The reserved-word check runs
  on the NFKC form.
- Response shapes follow the provider's OpenAPI document and TypeScript SDK;
  pagination and the create-conflict code still need a live check.

## Related

- Rules: `.agents/rules/rust/security.md`, `.agents/rules/config-and-service-urls.md`

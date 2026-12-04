# agent_mailbox

## What it is

Part of agent teammates: an email inbox and address of its own for each agent
account, made when the agent is created, which the agent reads, sends and
replies from through routes that take no mailbox id. Mail is hosted by a
provider (DeadSimple for now) behind the provider-neutral `MailProvider` port.

## Start here

- `src/domain/service.rs`: creating, reading, sending, releasing, and the
  provider listing walk; `src/domain/service/queued.rs` for queued sends.
- `src/domain/service/provisioning.rs`: provision, reconcile and setup.
- `src/domain/ports.rs`: `MailProvider`, `AgentMailboxRepository`,
  `AgentDirectory`, `TeammatesRollout`.
- `src/domain/arrivals.rs`: arriving mail: the screen, the outbox and the wake.
- `src/inbound/axum_router.rs`: agent routes and internal routes.
- `src/inbound/webhook.rs`: the provider's signed webhook.

## Scope

- Owns: `agent_mailboxes`, `agent_mailbox_sends`, `agent_mailbox_provisioning`,
  `agent_mailbox_messages`, and the provider adapter.
- Not here: agent removal → `crates/team_agents`; the fake provider →
  `crates/agent_mailbox_fake_vendor`; operator commands → `tooling/teammates_admin`.

## Boundaries

- Hosted by `services/email_service/src/composition/agent_mailboxes.rs`.
- Provisioned/released by authentication_service
  (`services/authentication_service/src/outbound/agent_mailboxes.rs`); admin
  read-only views go through `team_agents::outbound::email_service_mail` (REST
  via authentication_service, GraphQL via DSS).
- authentication_service's name reads show an agent's ready mailbox address,
  never its `.invalid` placeholder
  (`services/authentication_service/src/domain/shown_emails.rs`).

## Recipes

- Register the account-wide webhook: `tooling/scripts/register-deadsimple-webhook.sh`;
  email_service re-enables it at every startup.

## Checks

- `cargo test -p agent_mailbox --all-features` (`SQLX_OFFLINE` unset, migrated DB).

## Gotchas

- An agent only reaches its own mailbox: routes and tools use the caller's row
  and never take a mailbox id. Team admins' read-only internal `GET`s are the one
  other way in, and never create a mailbox. The service checks the mailbox the
  provider reports for every message, since the one server key reads any mailbox.
- Treat mail as untrusted: read only ids from the webhook body and read the
  message back; nothing from mail enters the `mail.received` event or a wake
  text, and `arrivals::screen` runs before any model. Provider content never
  authorizes anything.
- The raw HTML body is `serde(skip)` and never reaches the agent; only the
  admins' one-message read carries it, sanitized.
- One provider account serves every environment: mailboxes are tagged
  `macro-env:<environment>`, and a webhook for a mailbox not in this database is
  answered `204` and never read.
- Creates use the row's `create_key` as the idempotency key and record the
  mailbox at once; release deletes the row only unchanged (`delete_unchanged`).
  Keep both halves. Derive provider keys with `provider_key`, never raw.
- A send past a cap queues instead of failing; check `send_by_key` before
  counting or sending, so a retry finds a send that went out. `mail.changed`
  is a fire-and-forget hint (queued sends hint both ids); never retry/fail writes.
- Provider `401`/`402`/`403` is `KeyRefused` (a deployment fault). Only codes
  confirmed live go in `ADDRESS_TAKEN_CODES`; other conflicts retry under the
  same key.
- Display names are an allowlist checked on the NFKC form: they become the From
  phrase.
- Rollout is the creator's `enable-agent-teammates`; release is never gated.

## Related

- Docs: [agent mailboxes design](../../docs/design/agent-mailboxes.md)
- Rules: `.agents/rules/rust/security.md`,
  `.agents/rules/config-and-service-urls.md`

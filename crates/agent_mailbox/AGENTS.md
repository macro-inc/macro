# agent_mailbox

## What it is

Part of agent teammates: an email inbox and address of its own for each agent
account, made when the agent is created, which the agent reads, sends
and replies from through routes that take no mailbox id. Mail is hosted by a
provider (deadsimple.email for now) behind the provider-neutral `MailProvider`
port. Design: `docs/design/agent-mailboxes.md`.

## Start here

- `src/domain/service/provisioning.rs`: every seated agent has a mailbox
  (`provision` for the invite, `reconcile` to retry, backfill and release
  unseated agents', `setup` for the Mail pane).
- `src/domain/admin.rs`: operator views for `tooling/teammates_admin`
  (`mail list|release|delete-orphan`).
- `src/domain/service.rs`: creating the mailbox, the agent's reads
  and sends, release, and the one walk of each mailbox's provider listing
  into the index (`walk_next`, for mail the webhook never recorded).
  `src/domain/service/queued.rs`: queued sends (mail past the caps), the
  relay's `send_due`, cancel and the caps.
- `src/domain/ports.rs`: `MailProvider` (one server-side key),
  `AgentMailboxRepository`, `AgentDirectory`, `TeammatesRollout` (the
  agent's creator's `enable-agent-teammates`, `outbound/rollout.rs`; off
  answers `not_an_agent`, release is never gated).
- `src/inbound/axum_router.rs`: agent routes (`/email/agent-mailbox`; a send
  answers `200 sent` or `202 queued`, `DELETE /queued/{id}`, `GET /caps`) and
  the internal routes (`/internal/agent-mailboxes/user/{agent}`: `PUT` makes
  the mailbox, `DELETE` releases it, and the read-only `GET`s team_agents
  serves to team admins, the mailbox's with its setup state).
- `src/domain/snapshots.rs`: snapshots of the agent's mail for the cards it
  posts into channels (`MailSnapshots`): `POST /email/agent-mailbox/me/snapshots`
  takes one (`201`, or `200` with the one taken before for the same message
  and channel), `GET /email/agent-mailbox/snapshots/{snapshotId}` reads it
  for a participant of its channel (`404` for anyone else). Routes in
  `mail_snapshot_router`, storage and the channel check in
  `outbound/pg/snapshots.rs`.
- `src/wire.rs`: route bodies and error codes.
- `src/domain/arrivals.rs`: mail arriving: the screen, the outbox and the relay
  (publish `mail.received`, then wake the computer).
- `src/inbound/webhook.rs`: the provider's signed webhook
  (`/email/agent-mailbox/webhooks/deadsimple`).
- `src/bin/register_deadsimple_webhook.rs`: registers the account-wide webhook
  (`tooling/scripts/register-deadsimple-webhook.sh`), which always delivers.
  email_service checks it at every startup in dev and prod
  (`DeadSimple::ensure_mail_received_webhook`), turning it back on if the
  provider turned it off.

## Scope

- Owns: `agent_mailboxes`, `agent_mailbox_sends`, `agent_mailbox_provisioning`
  (failed attempts to make a mailbox, and their retry), `agent_mailbox_messages` (the mailbox index, the wake outbox and queued sends),
  `agent_mail_snapshots` (channel card snapshots), the provider adapter.
  Reads `comms_channel_participants` (owned by channels) for the snapshot
  check only.
- Not here: when an agent is removed → `crates/team_agents` (calls release
  through authentication_service's `outbound/agent_mailboxes.rs`); the fake
  provider → `crates/agent_mailbox_fake_vendor`.

## Boundaries

- Hosted by `email_service` (`composition/agent_mailboxes.rs`).
- Provision is called by authentication_service's invite; release on agent
  removal (best effort, then the reconciler) and account deletion (retried);
  the read-only `GET`s by its team_agents oversight reads
  (`outbound/agent_mailboxes.rs`).

## Checks

- `cargo test -p agent_mailbox --all-features` (`SQLX_OFFLINE` unset, migrated DB).

## Gotchas

- Every mailbox is tagged `macro-env:<environment>` by the environment that
  made it (`MailboxOwner`), since one provider account serves them all; only
  the tag says whose a mailbox no database knows is. Older mailboxes are
  untagged.
- The provider documents no code for its mailbox cap: a `403` with a
  `limit`/`quota` code on create is read as `MailboxLimit` (the fake's is
  `inbox_limit_reached`); confirm it live before relying on the reason.
- Every environment shares the provider account, so each one's webhook hears
  every environment's mail. A mailbox not in this environment's database is
  answered `204` (never a failure the provider counts) and never read.
- The webhook body is a hint: read only the ids from it and read the message
  back. Never let anything from mail into the `mail.received` event or a wake
  text; the screen in `arrivals::screen` runs before any model.
- An agent only ever reaches its own mailbox: its routes and tools use the
  caller's own row and never take a mailbox id. The one other way in is its
  team admins' read-only view through team_agents: the internal `GET` routes
  keyed by user id (`/internal/agent-mailboxes/user/{user_id}`, `/messages`,
  `/messages/{id}`) serve only that, after team_agents checks the caller is
  an admin of the agent's team, and they never make a mailbox
  (`existing_*` reads). The service checks the mailbox the provider reports
  for every message it returns, since the one server key could read any
  mailbox.
- Every create attempt uses the row's `create_key` as the provider idempotency
  key and records the provider mailbox as soon as it exists. A release deletes
  the row only as it read it (`delete_unchanged`) and goes round again if a
  create recorded one meanwhile; a create that finds the row gone deletes what
  it made. Keep both halves.
- Provider idempotency keys come from `provider_key(mailbox, operation)`;
  never send the agent's key raw.
- A send past a cap is never refused: it queues (`send_state 'queued'`, id
  `queued-<send_key>`); the relay claims it as `'sending'` under a lease
  (cancel answers `409 send_in_progress` then; an expired lease is claimed
  again) and sends it under the same `send_key`. A
  send that goes out stores its `send_key` too, so a retry finds it; check
  `send_by_key` before counting or sending. The queue is capped
  (`MAX_QUEUED_SENDS`, `send_queue_full`).
- Provider content (headers, injection scores, webhooks) never authorizes anything.
- A `401`/`402`/`403` from the provider is `KeyRefused` (a deployment fault, answered 500); the adapter never pays. A `409`
  on create is `AddressTaken` only for a code in `ADDRESS_TAKEN_CODES`
  (`address_taken`, the fake's); the provider documents none, so add one only
  once it is confirmed. Every other conflict is retried under the same key.
- Display names are an allowlist (letters, digits, spaces, `. - ' ( ) &`),
  never a denylist: they become the From phrase. The reserved-word check runs
  on the NFKC form.
- A snapshot is filled by code from the agent's own read of the message,
  never from the caller: only `messageId` and `channelId` come in. Every
  field is capped (`MAX_SNAPSHOT_*`, excerpt `MAX_EXCERPT_CHARS`, cut on a
  character boundary) and no more of the body than the excerpt is kept.
  Snapshot fields are mail content: spans record ids and sizes only. A
  snapshot's reader outside its channel gets `404`, never `403`.
- Response shapes follow the provider's OpenAPI document and TypeScript SDK;
  pagination and the create-conflict code still need a live check.

## Related

- Rules: `.agents/rules/rust/security.md`, `.agents/rules/config-and-service-urls.md`

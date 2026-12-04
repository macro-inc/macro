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
- `src/wire.rs`: route bodies and error codes.
- `src/domain/arrivals.rs`: mail arriving: the screen, the outbox and the relay
  (publish `mail.received`, then wake the computer).
- `src/domain/expectations.rs`: mail an agent expects (`POST
  /expectations`, `src/domain/service/expectations.rs`): while open,
  automated mail from that domain wakes the agent.
- `MailChanges` (`src/domain/ports.rs`, adapter `outbound/broker.rs`): after
  every index change a team admin sees (a send, a queued send claimed, sent,
  put off, failed or cancelled, a received message of any disposition, a
  walk's page, a body fetched on first open), the services publish a
  `mail.changed` hint with the message ids, for DSS's live view
  (`agent_mail_realtime`).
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
  `agent_mailbox_expectations` (mail an agent expects, by domain),
  the provider adapter.
- Not here: when an agent is removed → `crates/team_agents` (calls release
  through authentication_service's `outbound/agent_mailboxes.rs`); the fake
  provider → `crates/agent_mailbox_fake_vendor`.

## Boundaries

- Hosted by `email_service` (`composition/agent_mailboxes.rs`).
- Provision is called by authentication_service's invite; release on agent
  removal (best effort, then the reconciler) and account deletion (retried);
  the read-only `GET`s (`/user/{id}`, `/messages`, `/index`) by team_agents'
  oversight reads (`team_agents::outbound::email_service_mail`), which
  authentication_service serves over REST and DSS over GraphQL.
- authentication_service's name reads (`/user/get_names*`, `/user/name`)
  show an agent teammate's ready mailbox address as its `email` through the
  `MailboxAddresses` port (`outbound/pg/addresses.rs`, one primary-key batch),
  never its `.invalid` placeholder (`src/domain/shown_emails.rs` there).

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
- The screen holds back automated mail (a no-reply sender, `Auto-Submitted`,
  list or bulk headers), and a site's verification code is usually just
  that. So an agent registers an expectation (`{ fromDomain, until }`, at most
  `MAX_EXPECTATION` ahead and `MAX_OPEN_EXPECTATIONS` open) before it waits,
  and `MailArrivals::record` turns `Automated` into `Wake` for a sender on
  that domain or a subdomain while it is open. Only `Automated`: `HighRisk`
  stays. The teammate's sign-up and log-in skills register it in code
  before the form is sent (`expectMailFrom`); mail recorded before that
  stays automated.
- An agent only ever reaches its own mailbox: its routes and tools use the
  caller's own row and never take a mailbox id. The one other way in is its
  team admins' read-only view through team_agents: the internal `GET` routes
  keyed by user id (`/internal/agent-mailboxes/user/{user_id}`, `/messages`,
  `/messages/{id}`) serve only that, after team_agents checks the caller is
  an admin of the agent's team, and they never make a mailbox
  (`existing_*` reads). The service checks the mailbox the provider reports
  for every message it returns, since the one server key could read any
  mailbox.
- A message's HTML body (`MailMessage.html_body`, raw) never reaches the
  agent: it is `serde(skip)`, so the agent's routes, tools and context stay
  text. Only the admins' one-message read (`existing_message`) carries it, as
  `OverseenMailMessage`, sanitized with `email_utils::sanitize_email_html`
  and with a replyless copy, as the email view's bodies are.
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
- `mail.changed` is a hint, not an outbox: published after the write, never
  retried, never failing it; readers re-read on resubscribe. A queued send
  that goes out is hinted under both ids, since its id changes.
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

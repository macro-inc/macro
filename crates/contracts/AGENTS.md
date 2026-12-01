# contracts

## What it is

The Contracts signing engine: signing packets, the public signing links
recipients open without an account, the mail a packet sends, and the audit
log behind its Certificate of Completion. The web side is
`apps/web/src/features/contracts`.

## How it works

A packet is one aggregate (`domain::models::Packet`), stored whole as JSON in
`contract_packet_entities.state` in the shape the web app reads. Every change
takes one path: `PgPacketStore::change` locks the row, a pure transition in
`domain::lifecycle` decides the next state, `audit::seal_events` chains the new
log entries, and `notices::change_owed` works out the signing secrets and mail
the change owes by comparing the packet before and after. The packet, its
secrets, its outbox rows, and its document records commit together. The worker
then sends the outbox, records expiry and reminders, and deletes documents no
packet kept.

## Start here

- `src/domain/lifecycle.rs`: every packet transition, as pure functions.
- `src/domain/service.rs` and `service/`: the use cases for a sender
  (`sender.rs`), the holder of a link (`signing.rs`), and the worker
  (`upkeep.rs`).
- `src/domain/notices.rs`: who is written to, and with which link, after a change.
- `src/outbound/pg_packet_store.rs`: the transaction every change runs in.
- `src/inbound/router.rs`: the sender's routes (`/contracts`, a Macro user) and
  the signing routes (`/contracts/signing`, a link's secret and no account).

## Scope

- Owns: the `contract_*` tables, packet rules, signing links, packet mail.
- Not here: PDF bytes → the static file service; mail transport →
  `crates/ses_client`; whether an address is suppressed →
  `macro_db_client::blocked_email`.

## Boundaries

- Used by: `services/document_storage_service` (routes and the worker).

## Recipes

- Add a transition: `domain/lifecycle.rs` (+ test) → a method in
  `domain/service/` that calls `transition` → a route in `inbound/router/` and
  its entry in `ContractsApi` → regenerate the clients (`add-http-endpoint` guide).
  A route that mails anyone, or hands out a signing link, also goes in `SENDS`
  in `crates/agent_correlation/src/scope.rs`, so an agent run that sends
  nothing is refused it.
- Add a kind of mail: `MailKind` in `domain/ports.rs` → `notices.rs` (when it
  is owed) → `outbound/ses_mailer/wording.rs` (what it says).

## Checks

- `cargo test -p contracts` (`SQLX_OFFLINE` unset; needs local MacroDB).
- If a response's shape changed, a test fails until the web app's copy of the
  server's responses is renewed:
  `cargo test -p contracts renew_the_web_apps_copy -- --ignored`, then
  `bunx vitest run src/features/contracts` in `apps/web`. The copy is
  `apps/web/src/features/contracts/tests/server-wire.json`; the web app's
  validators must read it without dropping anything.

## Gotchas

- A signing secret is stored only as its SHA-256. It works while the packet
  still shows the access it was issued for (`access.tokenId`) as the
  recipient's, so voiding, replacing a document, or signing ends every link
  without touching `contract_signing_tokens`. Never check a link another way.
- The secret reaches the server only in the `x-macro-signing-link` header, and
  a mailed link carries it in the URL fragment (`/app/sign#<secret>`), which a
  browser never sends to a server. Do not put it in a path, a query, a span,
  or a log line. An outbox row holds it until the mail is sent.
- Who the sender is among the recipients is decided here, from the sender's
  own address, never taken from the caller: a recipient marked as the sender
  is mailed no link. A link the sender takes for anyone else is recorded
  (`audit.link_issued`), so a signature made with it is traceable.
- A document's name travels in the `x-macro-document-name` header, not the
  query, so it stays out of URLs.
- Statuses are derived (`status::packet_status`), never stored. `due_at` is
  only when the worker must look again; it decides nothing.
- The worker re-decides each due packet under its row lock. Replicas may pick
  the same packet; the second finds nothing due and sends nothing.
- Mail goes through the outbox, never straight from a request, so the agent
  host needs no mail permission and a crash cannot lose a queued message. A
  message can be sent twice if a replica dies between sending and deleting it.
- A document's file is deleted only after its `contract_documents` row is, so
  a packet can never take a document whose bytes are gone.
- A static file's id is enough to read it. Never send `file_id` to a client;
  serve the bytes through `ContractsService`, which checks who is asking.
- Recipients' addresses, user agents, and IP addresses are personal data:
  keep them off spans and out of logs.
- Mail that will never arrive (a suppressed address, or the last retry
  failed) is recorded on the packet (`audit.mail_undelivered`). A change that
  mails people is first tried on the packet as it is and its cost counted
  against the sender's daily allowance; a refused change costs nothing.
- `audit::record_is_intact` checks the chain, each merged-in log, and, once
  sent, that what the packet holds now is what its last entry recorded. It
  shows the stored record is consistent with itself. It is not proof nobody
  with database access rewrote the log and the packet together.

## Related

- Rules: `.agents/rules/rust/` · Skill: `cloud-storage-hexagonal-architecture`
  · Docs: `docs/agent-guide/contracts.md`

# whatsapp_linked

## What it is

The WhatsApp provider of external chats: personal WhatsApp accounts linked as
devices, owner-bound pairing, the account's chat list and rosters, adding a
group or direct chat as the adder's own `ExternalChat`, ingesting traffic, and
sending from each person's own account. `WhatsAppProvider` implements
`crates/external_chat`'s `ChatProvider`.

## How it works

Document storage (DSS) serves `/whatsapp/*` and composes this crate;
`services/whatsapp_session_service` runs the WhatsApp sessions and calls
`domain::session::SessionService` in-process. The two share no HTTP: only
MacroDB rows and Postgres `NOTIFY` (`src/signals.rs`), sent inside the writing
transaction.

## Start here

- `src/domain/service.rs`: DSS use cases for account, pairing and chat list.
- `src/domain/provider.rs`: `ChatProvider` (adoption, senders, members, sends).
- `src/domain/session.rs` + `src/domain/events.rs`: the session-service API.
- `src/outbound/pg/ingest.rs`: identity resolution, quarantine and message writes.
- `src/outbound/pg/chats.rs`: the chat list and history backfill.
- `src/outbound/pg/sends.rs`: the send outbox and dispatch fence.

## Scope

- Owns: WhatsApp accounts, pairing, rosters, lookups, pictures, ingest, sends.
- Not here: the timeline, read state, sharing, send validation, uploads, rate
  limits and `/external-chats` routes → `crates/external_chat`.

## Boundaries

- Depends on: `external_chat`, `entity_access_db_utils`,
  `entity_registry_db_utils`, `share_permission_db_utils`.
- Used by: DSS (`services/document_storage_service/src/external_chat.rs`) and
  the session service.

## Checks

- `cargo test -p whatsapp_linked --all-features` (`SQLX_OFFLINE` unset); its
  Postgres tests also cover `external_chat` end to end.
- Build `--no-default-features --features ports` and `inbound` separately:
  domain dependencies must come from `ports`, not only the Postgres adapter.

## Gotchas

- Pairing routes refuse an agent's program (`refuse_programs` in
  `src/inbound/router.rs`): a QR code or passkey links a lasting device. Pairing
  reads and account controls need a human session.
- Lock order: accounts, then groups (a batch in UUID order), then child rows.
  Every session-service write takes the account row lock at its `lease_epoch`;
  `ExternalChatError::Fenced` means stop that account now.
- `dispatch_started_at` is written before submission; a dispatched send with no
  outcome becomes `unknown` on takeover and is never resent.
- View access is independent of WhatsApp membership; only the adopter gets an
  owner grant. Look chats up by `(provider, remote_id)`.
- Store messages, reactions, attachments and poll votes in the `external_chat_*`
  tables, never the native comms tables.
- Names and pictures come through `src/domain/people.rs` (`ChatNames`); never
  read the session's LID store for them. A person's picture is only ever under
  their own JIDs.
- Spans record chat kind and flags, never names, phone numbers or addresses.
- Attachment bytes cross Postgres (`external_chat_media_blob`, at most 32 MiB)
  because the session service has no file storage; never read the sealed
  `events::Media::locator`.
- History is never requested from the phone without the owner's Import.

## Related

- Docs: [external chats](../../docs/architecture/external-chats.md),
  [WhatsApp linked devices](../../docs/architecture/whatsapp-linked-devices.md)
- Rules: `.agents/rules/observability.md`

# whatsapp_linked

The WhatsApp provider of external chats: personal accounts linked as devices,
owner-bound pairing, rosters, adopting chats as the adder's own `ExternalChat`,
ingest and sends from each person's own account. DSS serves `/whatsapp/*`;
`services/whatsapp_session_service` runs the sessions and calls
`domain::session::SessionService` in-process. They share no HTTP: only MacroDB
rows and Postgres `NOTIFY` (`src/signals.rs`) sent inside the writing
transaction. Timeline, sharing and `/external-chats` live in
`crates/comms/external_chat`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p whatsapp_linked_core -p whatsapp_linked_inbound -p whatsapp_linked_outbound --all-features` (also covers `external_chat`
  end to end).
- Build `--no-default-features --features ports` and `inbound` separately:
  domain dependencies must come from `ports`.

## Gotchas

- Pairing routes refuse an agent's program (`refuse_programs`): a QR code or
  passkey links a lasting device. Pairing reads and account controls need a
  human session.
- Lock order: accounts, then groups (a batch in UUID order), then child rows.
  Every session-service write takes the account row lock at its `lease_epoch`;
  `ExternalChatError::Fenced` means stop that account now.
- `dispatch_started_at` is written before submission; a dispatched send with no
  outcome becomes `unknown` on takeover and is never resent.
- View access is independent of WhatsApp membership; only the adopter gets an
  owner grant. Look chats up by `(provider, remote_id)`.
- Store messages, reactions, attachments and votes in `external_chat_*`
  tables, never the native comms tables.
- Names and pictures come through `ChatNames`, never the session's LID store; a
  person's picture is only ever under their own JIDs.
- Spans record chat kind and flags, never names, phone numbers or addresses.
- Attachment bytes cross Postgres (`external_chat_media_blob`, at most 32 MiB);
  never read the sealed `events::Media::locator`.
- History is never requested from the phone without the owner's Import.

[External chats](../../../../docs/architecture/external-chats.md),
[WhatsApp linked devices](../../../../docs/architecture/whatsapp-linked-devices.md)

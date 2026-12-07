# external_chat

The provider-neutral part of external chats: a chat from another messaging service
(WhatsApp is the one provider) added to Macro as an independently shared `ExternalChat`
entity, over the `external_chat*` tables. A provider (`crates/comms/whatsapp/whatsapp_linked`)
implements `ChatProvider`; DSS composes `ExternalChatService<WhatsAppProvider>` and drains
the notification and attachment outboxes (`effects.rs`, `media.rs`). This crate never
depends on a provider. Docs: `docs/architecture/external-chats.md`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p external_chat_core -p external_chat_inbound -p external_chat_outbound --all-features`. The end-to-end Postgres tests of these
  reads need the WhatsApp ingest and live in `whatsapp_linked`
  (`cargo test -p whatsapp_linked_core -p whatsapp_linked_inbound -p whatsapp_linked_outbound --all-features`, `SQLX_OFFLINE` unset).
- Check `--no-default-features --features ports` and `inbound` independently.

## Gotchas

- No provider tables (`whatsapp_*`) in this crate's SQL, and its SQL never names anyone:
  provider data, `People` (senders, reactors, voters) included, comes through
  `ChatProvider`.
- A provider's adapter writes the generic tables through the public transaction helpers
  in `outbound/src/pg.rs` (`notify`, `notify_change`, `lock_chat_in`, ...).
- HTTP error JSON, codes and some messages still name WhatsApp; they are API and change
  only with the web app.
- View access is `external_chat_access_level`; bot view receipts read but never borrow a
  person's account, sends or unread cursor (`view_scope`).
- The send route refuses an agent's program (`macro_authorization::is_agent_run`) unless
  `SendReply.user_confirmation` quotes the user's approval
  (`refuse_unconfirmed_program_send`, 403 `confirmation_required`), as email send does.
  The quote is dropped (`send_intent`) before the idempotency digest and the stored send.
- Uploads only stage a file, so they are not checked: nothing leaves until a confirmed
  send names it.

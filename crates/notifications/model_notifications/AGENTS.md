# model_notifications

Wire models for every notification kind Macro sends: one metadata struct per
kind under `src/metadata/`, the digest state machine, and device and
unsubscribe types. Who gets notified and delivery belong to `notification`
and `notification_service`. `src/lib.rs`'s re-exports list every kind;
`NotifEvent::EVENT_TYPES` lists each variant's stored event type name.

## Gotchas

- Metadata is stored: new fields need a serde default so older rows still
  read (`has_attachments` defaults to false, so old rows read as none).
- The channel push and digest body is the message's plain text without its
  reply quote, or "Sent an attachment" when it is empty and has attachments;
  the web inbox mirrors it.
- `channel_message_without_reply_quotes` keeps a message as written but for
  the quotes it opens with; `channels` stores an invite's `messageContent`
  through it, and the invite email writes it as plain words.
- Channel push destinations (`src/metadata/channel_push.rs`) carry the known
  thread root so clients open directly without fetching metadata.
- `external_chat_message` carries the provider, chat name and message id for
  navigation; its body names the provider.

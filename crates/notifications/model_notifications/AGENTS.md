# model_notifications

## What it is

Part of the notifications feature. Wire models for every notification kind
Macro sends: metadata payloads, the digest state machine, device/unsubscribe
types.

## Start here

- `src/lib.rs`: `NotificationTemporalData` and the full re-export list of
  metadata types — the fastest way to see every notification kind that exists.
  `NotifEvent::EVENT_TYPES` lists each variant's stored event type name.
- `src/metadata.rs` + `src/metadata/`: one metadata struct per notification
  kind (channel, CRM discussion, initiative discussion, reminder, …).
- GitHub PR payloads are re-exported from `github_pr_notification_types`.
  Stored-event dispatch remains in `src/lib.rs`.
- `src/metadata/channel_push.rs`: channel push destinations, including the known
  thread root so clients can open directly without fetching notification metadata.
- `src/digest_state.rs`: the digest batching state machine.
- `src/device.rs`, `src/unsubscribe.rs`: device type and per-user unsubscribe.

## Scope

- Owns: the typed payload for each notification kind and digest/unsubscribe
  state. Not the decision of *who* gets notified or delivery — those are
  `notification`/`notification_service`.

## Boundaries

- Depends on: `macro_user_id`, `mention_utils`, `entity_kind`, `model_owner`,
  `pagination_types`, `notification`, `invite_email`.
- Used by: `agent_harness`, `agent_tools`, `attention_feed`, `authentication_service`,
  `calendar_events`, `channels`, `complete_graph`, `document_cognition_service`,
  `document_storage_service`, `email_formatting`, `email_service`, `github`,
  `graphql_notification`, `graphql_work_feed`, `messages`, `notification_db_client`,
  `notification_inbox`, `notification_service`, `properties`, `reminders`, `teams`,
  `work_feed`.

## Recipes

- Add a new notification kind: new struct in `src/metadata/<area>.rs` (or
  `src/metadata.rs` for a small one) → re-export from `src/lib.rs` →
  `notification_service` (dispatch) → `notification_db_client` (storage).

## Checks

- `cargo test -p model_notifications` (`SQLX_OFFLINE` unset).

- Channel send, reply and mention metadata store `has_attachments` (serde
  default false, so older rows read as none). The push and digest body is the
  message's plain text without its reply quote, or "Sent an attachment" when
  it is empty and has attachments; the web inbox mirrors it.
  `channel_message_without_reply_quotes` keeps a message as written but for
  the quotes it opens with; `channels` stores an invite's `messageContent`
  through it, and the invite email writes it as plain words.
- `external_chat_message` carries the provider, chat name and message id for external chat navigation; its body names the provider.

## Related

- Rules: `.agents/rules/rust/architecture.md`

# messages

Messaging and anchored discussions on channels, documents and other entities:
models, authorization, mentions, notification policy, and HTTP, Postgres and
delivery adapters. Most modules are feature-gated (`ai_tools`, `annotations`,
`broker`, `delivery`, `inbound`, `outbound`, `ports`, `schema`): check
`[features]` before adding a dependency edge. Every adapter calls
`MessageServiceApi` (`src/domain/api.rs`).

## Checks

- `cargo test -p messages --all-features` (`SQLX_OFFLINE` unset).
- Persist `detected_language` with the canonical text on posts, content edits, historical imports, and call-root writes; leave short or uncertain text null and never infer language while reading.

## Gotchas

- `DiscussionParentType::from_parent` is exhaustive: a new `MessageParent`
  variant decides there whether the AI tools address it.
- A new `ThreadAnchor` kind needs a migration admitting its `type` in
  `comms_message_threads_anchor_check` (`NOT VALID`, then `VALIDATE`) and a
  round-trip test in `src/outbound/pg_message_repo/test.rs`; service tests use
  an in-memory repo and never meet the constraint.
- New posts use the message sender receipt to keep signed code-mode
  attribution; every other operation uses the caller receipt. Tools change a
  message as their bot only when `Message::posted_by_bot_for` says so.
- `triggered_via` is a display label only; over HTTP it comes only from the
  signed `agent_via` claim, never the body. `attribution` stays server-set.
- `notification_policy` only narrows who is notified; `Silent` notifies no one
  but delivery, search, mention events and agent triggers still run.
  Non-channel parents accept only `Default` over HTTP, since their delivery
  grants access.
- A finalized bot reply carries `completed_reply` so agent triggers treat it as
  a new post; streaming updates and ordinary edits never do.
- Every composition that posts or edits calls `with_media_sizes`, so
  `static/image` and `static/video` attachments get sizes; stored sizes are
  never re-read. Local stacks can't measure and post unsized.
- Only `ensure_call_root` creates `MessageKind::CallRoot` messages. Deleting a
  call chat's first message tombstones only that message.
- `src/outbound/record_merge.rs` moves a merged CRM record's messages and
  threads in one statement: the root key isn't deferrable.

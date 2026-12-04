# channel_bots

Built-in agents for document comments and channel messages: reads committed posts from the
common message boundary, decides whether to trigger, authorizes, and replies through the
same boundary. Hosted by `services/document_storage_service`. Bot CRUD → `crates/bots`;
the message store → `crates/channels`, `crates/messages`.

## Recipes

- Change what triggers a reply: `src/domain/trigger_detector.rs` →
  `src/outbound/fast_model_trigger_classifier.rs` (implicit triggers only).
- Change how a reply is delivered: `src/outbound/agent_loop_responder.rs` →
  `src/outbound/conversation.rs` → `src/outbound/lexical_comment_marks.rs` (document
  comments only).

## Checks

- `cargo test -p channel_bots` (`SQLX_OFFLINE` unset).

## Gotchas

- Implicit (non-mention) triggers go through the fast-model classifier, not the main agent
  model; keep that path cheap, it runs on every message.
- Attributed bot messages trigger like human ones (mention or inferred), never Macro AI's
  own; `messages::domain::agent_hops::MAX_AGENT_HOPS` is checked first, before any
  classifier call. Unattributed bot posts trigger nothing.
- A post a user made through a client (an MCP client) is sent as Macro AI's bot with
  `triggered_via` set. It is the client's, not Macro AI's: a thread whose only Macro AI
  messages are such posts is not a Macro AI thread, so a reply to one infers nothing; only
  an explicit `@macro` mention invokes Macro.

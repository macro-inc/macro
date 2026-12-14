---
pr: 722
title: "fix(agent-harness): keep user ids and the chat token out of harness spans"
date: 2026-12-10
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
paths:
  - ".agents/rules/observability.md"
  - "crates/ai/sessions/agent_harness/core/src/app_connections.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/lifecycle.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/open.rs"
  - "crates/ai/sessions/agent_harness/outbound/src/egress.rs"
  - "postmortems/2026/2026-12-10-pr722-keep-user-ids-and-the-chat-token-out-of-harness-spans.md"
  - "rules/ast-grep/rust-agent-harness-no-user-id-in-telemetry.yml"
  - "rules/ast-grep-tests/rust-agent-harness-no-user-id-in-telemetry-test.yml"
  - "services/agent_harness_service/src/cognition/api/attachments/get_chats_for_attachment.rs"
  - "services/agent_harness_service/src/cognition/api/chats/chat_history_batch_messages.rs"
  - "services/agent_harness_service/src/cognition/api/confirmed_actions.rs"
  - "services/agent_harness_service/src/cognition/api/database_query.rs"
  - "services/agent_harness_service/src/cognition/api/stream/chat_message.rs"
  - "services/agent_harness_service/src/cognition/api/stream/stop.rs"
  - "services/agent_harness_service/src/cognition/api/stream/util/chat_message.rs"
  - "services/agent_harness_service/src/cognition/api/stream/util/chat_permissions.rs"
  - "services/agent_harness_service/src/cognition/api/structured_completion.rs"
  - "services/agent_harness_service/src/cognition/service/chat_renamer.rs"
  - "services/agent_harness_service/src/cognition/service/get_chat.rs"
  - "services/agent_harness_service/src/cognition/service/notification.rs"
severity: user-facing
source: written
---

# fix(agent-harness): keep user ids and the chat token out of harness spans

[#722](https://github.com/macro-inc/macro-internal/pull/722).

## Symptom

Agent harness and chat spans and logs carried the session owner's or the
caller's email address, as `owner`, `sender`, `user_id` or an unskipped
argument. The chat stream span also carried the caller's access token, the
system prompt and the user's id.

## Root cause

A `MacroUserIdStr` (and an `Owner` for a user) prints the email address by
both `Display` and `Debug`. Harness spans named it as a field (`%owner`,
`sender = %actor`, `user_id = %...macro_user_id`), and `#[tracing::instrument]`
recorded unskipped identity arguments by `Debug`. `stream_and_save_message`
skipped only a few of its arguments, so `jwt_token`, `system_prompt` and
`user_id` became span fields.

## Fix

Drop the identity fields and skip the identity arguments. Spans keep the
session id, bot id or owner kind already there, and HTTP handlers record the
caller's `fusion_user_id`, as the import routes do. `stream_and_save_message`
records only its chat, message and stream ids and the model; its trace event
logs the message count instead of the messages. `send_chat_notification`
also skips the summary it was recording.

## How it was found

A code review of the harness against the observability rule.

## Prevention

ast-grep `rust-agent-harness-no-user-id-in-telemetry` fails a span or log
field in the harness family that names `macro_user_id`, `owner`, `actor`,
`sender`, `user_id` or `recipient_id`. It reads names only, so an unskipped
identity argument is still caught only in review.

## Prior art

- [#11163](https://github.com/macro-inc/macro/pull/11163) `postmortems/2026/2026-11-18-pr11163-keep-user-email-addresses-out-of-spans-and-logs.md`: `MacroUserIdStr` prints the address by `Display` and `Debug`, so `#[instrument]` must skip identity arguments.
- [#11784](https://github.com/macro-inc/macro/pull/11784) `postmortems/2026/2026-11-21-pr11784-record-the-opaque-user-id-on-import-spans-not-the.md`: handlers record `user_context.fusion_user_id` instead of the email-bearing id.
- [#12522](https://github.com/macro-inc/macro/pull/12522) `postmortems/2026/2026-11-30-pr12522-keep-message-bodies-and-user-ids-out-of-send-spans.md`: select span fields explicitly instead of recording arguments.
- [#12520](https://github.com/macro-inc/macro/pull/12520) and [#11712](https://github.com/macro-inc/macro/pull/11712): the same leak fixed in team membership and contacts spans.
- Pattern: each fix covered one area by hand and added no check, so the leak recurred in the next one; this one adds a scoped ast-grep rule.

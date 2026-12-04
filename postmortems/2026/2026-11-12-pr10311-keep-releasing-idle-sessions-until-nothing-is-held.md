---
pr: 10311
title: "fix(agent-harness): keep releasing idle sessions until nothing is held"
date: 2026-11-12
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_inmem"
  - "agent_session"
  - "coding_agent_worker"
  - "email"
  - "email_api_client"
  - "email_service"
  - "macro_entrypoint"
  - "universal_input"
paths:
  - ".agents/rules/observability.md"
  - "Cargo.lock"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/Cargo.toml"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/external_replies.rs"
  - "crates/agent_harness/src/domain/service/idle.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/chat_reply/conversations.rs"
  - "crates/agent_harness/src/domain/service/test/chat_reply/conversations/notifications.rs"
  - "crates/agent_harness/src/domain/service/test/idle_release.rs"
  - "crates/agent_harness/src/domain/service/test/notifications.rs"
  - "crates/agent_harness/src/domain/service/test/warm.rs"
  - "crates/agent_harness/src/domain/service/warm.rs"
  - "crates/agent_harness/src/testing/helpers/containers.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/replay.rs"
  - "crates/agent_inmem/src/domain/replay/test.rs"
  - "crates/agent_inmem/src/outbound/manager/test.rs"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/service/presentation.rs"
  - "crates/agent_session/src/domain/updates.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/watches.rs"
  - "crates/email_api_client/src/domain/service.rs"
  - "crates/email_api_client/src/domain/service/attachments.rs"
  - "crates/email_api_client/src/domain/service/blocklist.rs"
  - "crates/email_api_client/src/domain/service/contacts.rs"
  - "crates/email_api_client/src/domain/service/labels.rs"
  - "crates/email_api_client/src/domain/service/messages.rs"
  - "crates/email_api_client/src/domain/service/raw_message.rs"
  - "crates/email_api_client/src/domain/service/send.rs"
  - "crates/email_api_client/src/domain/service/sync.rs"
  - "crates/macro_entrypoint/src/test.rs"
  - "crates/universal_input/src/domain/fallback.rs"
  - "rules/ast-grep/rust-span-field-recorded-once.yml"
  - "services/agent_harness_service/src/code_mode/reviews.rs"
  - "services/agent_harness_service/src/cognition/service/database_query.rs"
  - "services/agent_harness_service/src/containers.rs"
  - "services/agent_harness_service/src/containers/test.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/email_service/src/bin/backfill_outlook_snippets/process.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): keep releasing idle sessions until nothing is held

[#10311](https://github.com/macro-inc/macro/pull/10311), merged 2026-11-12.

## Symptom

The count of held in-process sessions and Tokio tasks kept rising after idle release was
introduced.

## Root cause

The command worker retired after one release attempt, and replay treated presented
code-mode cards as tool calls, blocking live and replay equality. Release span fields
also exported both the initial false and final true values.

## Fix

`crates/agent_harness/src/domain/service/queue.rs` retries until the release outcome
holds nothing. `service/idle.rs` reports the outcome with span fields recorded once.
Presented card frames are marked and skipped by in-memory replay.

## How it was found

Production session and task gauges rose over 11 hours despite a stable worker count. A
release span disagreed with the actor's release log.

## Prevention

`crates/agent_harness/src/domain/service/test/idle_release.rs` covers idle release
outcomes and retry. `crates/agent_inmem/src/domain/replay/test.rs` covers replay, and
the diff adds the `rust-span-field-recorded-once` ast-grep check.

## Prior art

- [#10248](https://github.com/macro-inc/macro/pull/10248): Introduces release of idle in-process sessions.

---
pr: 8398
title: "fix(agents): finish external chat replies in their threads"
date: 2026-10-21
area: "agents"
crates:
  - "agent_fold"
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
  - "coding_agent_worker"
  - "folds"
  - "macro_db_client"
paths:
  - ".sqlx/query-25208ebed599177a660882160bff7be6d5b824eb5105d011ae5022fd13e7bc2e.json"
  - ".sqlx/query-33967c4adbd4740a8727a3b9e9bf9868bec30abd9d7167405ab8538a22061786.json"
  - ".sqlx/query-3c40a776fab0a69c58a9e678f4105de20ab0211e16ebee133c525038756a8955.json"
  - ".sqlx/query-4617fc1eaba9af17740995099cef925249e1588ac5cdb06f923d7ebe8857fdc5.json"
  - ".sqlx/query-a5663ccacceeaf52b7cacdaf1b1c4bf6f8ed6f388431936b4acd4a4d7a0b5ef2.json"
  - ".sqlx/query-a9c50843be9eb3599ca16eb6ff151bd53a1d93d00f410b9149bd1a739a506072.json"
  - ".sqlx/query-b2eedf26966f407965c2e7d622ef45fe238ac01a5839f03a351c166f14df282d.json"
  - ".sqlx/query-e6b8e45854aa72c1ce7680892effad427be91805e1363ed0baf1f199f5f74418.json"
  - ".sqlx/query-f6086ce0947015c7b6bc60e3989d0e47dd16be52a456c8891998cb65180cab02.json"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/external_replies.rs"
  - "crates/agent_harness/src/domain/mod.rs"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/external_replies.rs"
  - "crates/agent_harness/src/domain/service/open.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/external_replies.rs"
  - "crates/agent_harness/src/domain/service/test/external_replies/load.jsonl"
  - "crates/agent_harness/src/outbound/channel_announcer.rs"
  - "crates/agent_harness/src/outbound/external_replies.rs"
  - "crates/agent_harness/src/outbound/external_replies/test.rs"
  - "crates/agent_harness/src/outbound/mod.rs"
  - "crates/agent_harness/src/testing/helpers/announcer.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/action_history.rs"
  - "crates/agent_session/src/domain/action_history/test.rs"
  - "crates/agent_session/src/domain/mod.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/testing.rs"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/dispatch.rs"
  - "crates/coding_agent_worker/src/outbound/agent_session.rs"
  - "crates/coding_agent_worker/src/outbound/agent_session/test.rs"
  - "crates/coding_agent_worker/src/trigger.rs"
  - "crates/coding_agent_worker/src/trigger/test.rs"
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/src/domain/lifecycle.rs"
  - "crates/folds/agent_fold/src/domain/model.rs"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261020212519_agent_external_replies.sql"
  - "crates/macro_db_client/migrations/20261020223622_external_reply_recovery_deadline.sql"
  - "docs/agent-guide/ai-chat.md"
  - "docs/development/database.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(agents): finish external chat replies in their threads

[#8398](https://github.com/macro-inc/macro/pull/8398), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

An external chat agent can finish its answer in a session while its channel reply remains at “Thinking…”. The mention announcement and macrod control request arrive independently, and the control request did not preserve the triggering message ID needed to find that reply.

## Fix

Macrod now uses the source message UUID as the action ID. The harness durably joins the authorized reply destination and terminal result, regardless of arrival order:

```text
mention announcement ----> reply destination + reserved message ID --+
                                                                    +--> thread reply
macrod control ----------> action ID + terminal result --------------+
```

Recovery retries message updates without prompting the agent again. It can reconstruct a missed completion from one durable log snapshot, including original turns hidden by a later session load.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

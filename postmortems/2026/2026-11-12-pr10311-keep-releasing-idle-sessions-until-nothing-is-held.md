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
source: backfilled
---

# fix(agent-harness): keep releasing idle sessions until nothing is held

[#10311](https://github.com/macro-inc/macro/pull/10311), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

#10248 released idle in-process sessions, but in production the held-session
gauges still grow without bound: `ahs.inmem.store_sessions` went 18 → 325 and
`ahs.tokio.alive_tasks` 594 → 4,029 over 11 hours (about 10.6 tasks per held
session), while `ahs.harness.workers` stayed at 4–15.

Three things combine:

- **A worker gives up after one try.** At its idle timeout a command worker
  tried the release once and retired whatever came of it. Of 432 idle timeouts
  in 11 hours, about 230 really released (the actor's `released while idle`
  log). The rest kept the session's conversation, agent task and actor until
  its next command, which for most sessions never comes.
- **Sessions that presented a code-mode view never compared lossless.** The
  session writes a presented card (a view, a review) into the log itself, and
  the in-process agent never sees it. Replay rebuilt it as a tool call, so the
  rebuild never matched the live conversation. About 16% of sampled releases
  stopped here.
- **The span reported every release as failed.** `agent.session.idle_release`
  declared `closed_actor = false` and `released = false` and recorded `true`
  later. tracing-opentelemetry 0.32 exports both values, and Datadog keeps the
  first, so every span read `released=false`. For example, one session's span
  says not released while the actor logged its release in the same
  millisecond.

The warm-session reaper is a separate bug, fixed in #10310: unclaimed warm
sessions are never expired, so they are held too.

## Fix

```
idle timeout ──► release_idle(attempt) ──► IdleRelease
                                             │
             Released / OtherRuntime ◄───────┼──► NotLossless / Failed
             (nothing held here)             │      keep worker, back off:
                    │                        │      1×, 2×, 4×, then 16× the timeout
             retire worker                   │
                                             └──► NotQuiet / Busy / NotAttached
                                                    keep worker, retry at 1×
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

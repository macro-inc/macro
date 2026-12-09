---
pr: 9908
title: "fix(calls): require PostHog config and shorten flag timeout"
date: 2026-11-05
area: "calls"
crates:
  - "document_storage_service"
  - "web"
paths:
  - "apps/web/src/features/channel/Call/discussion/CallDiscussionContent.test.tsx"
  - "apps/web/src/features/channel/Call/discussion/CallDiscussionContent.tsx"
  - "apps/web/src/features/channel/Call/discussion/browser-test/call-thread.browser.e2e.ts"
  - "apps/web/src/features/channel/Call/discussion/call-discussion.ts"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/types.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/calls.md"
  - "docs/design/call-chat-in-channel.md"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/config.rs"
  - "services/document_storage_service/src/config/test.rs"
  - "services/document_storage_service/src/server.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: user-facing
source: enriched
---

# fix(calls): require PostHog config and shorten flag timeout

[#9908](https://github.com/macro-inc/macro/pull/9908), merged 2026-11-05.

## Symptom

Missing PostHog configuration silently disabled channel call threads, and its flag check could add up to three seconds to call setup.

## Root cause

The flag adapter was optional during startup and remote evaluation used a three-second budget.

## Fix

Startup requires `POSTHOG_API_KEY` and always constructs the adapter. Call startup limits the flag check to 300 ms and retains the `call_chat` fallback.

## How it was found

_not recorded_

## Prevention

The PR records checks for missing-key startup rejection and local required-key emission.

## Prior art

None found.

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
source: backfilled
---

# fix(calls): require PostHog config and shorten flag timeout

[#9908](https://github.com/macro-inc/macro/pull/9908), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Stacked on #9878. Missing PostHog configuration silently disables channel-call threads, and remote flag evaluation can add up to three seconds to call creation.

## Fix

- Require `POSTHOG_API_KEY` at startup and always wire the flag adapter.
- Bound call-start flag evaluation to 300 ms, retaining the existing per-call fallback to `call_chat`.
- Supply a no-Doppler boot placeholder and cover missing-key startup rejection and local required-key emission.
- Update the configuration and rollout documentation.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/discussion/CallDiscussionContent.test.tsx`
- `apps/web/src/features/channel/Call/discussion/browser-test/call-thread.browser.e2e.ts`

## Prior art

_not recorded_

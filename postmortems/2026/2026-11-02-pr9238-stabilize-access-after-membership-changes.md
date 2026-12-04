---
pr: 9238
title: "fix(channels): stabilize access after membership changes"
date: 2026-11-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/channel-entity.test.ts"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/primitives/create-channel-detail.test.ts"
  - "apps/web/src/features/channels-view/primitives/create-channel-detail.ts"
  - "apps/web/src/lib/queries/channel/browser-test/access.browser.e2e.ts"
  - "apps/web/src/lib/queries/channel/browser-test/adapters.ts"
  - "apps/web/src/lib/queries/channel/browser-test/harness.tsx"
  - "apps/web/src/lib/queries/channel/browser-test/index.html"
  - "apps/web/src/lib/queries/channel/browser-test/playwright.config.ts"
  - "apps/web/src/lib/queries/channel/browser-test/vite.config.ts"
  - "apps/web/src/lib/queries/channel/detail-cache.test.ts"
  - "apps/web/src/lib/queries/channel/detail.ts"
  - "apps/web/src/lib/queries/channel/tests/detail-cache-fixture.ts"
  - "docs/agent-guide/assets/channel-access-cache-desktop.png"
  - "docs/agent-guide/assets/channel-access-cache-phone.png"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): stabilize access after membership changes

[#9238](https://github.com/macro-inc/macro/pull/9238), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

A local cache projection could replace a readable conversation with “Conversation unavailable” after membership changed. Conversely, a stale positive cache row could restore the detail after the server returned no channel or denied access.

[MACRO-4448](https://macro.com/app/task/01a18e89-8293-7c12-8de6-e6d3b1fb2fcb)

## Fix

Completed server results decide channel availability. Live cache updates can update an admitted channel, but contradictory membership hints trigger bounded server confirmation. The current channel and client scope the decision, and reopening resets the confirmation guard.

Unavailable routes subscribe to the existing notification refresh coordinator, so invites and reconnects can restore access before the message view mounts. Pending retries preserve the last unavailable state until a server grant arrives.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/channel-entity.test.ts`
- `apps/web/src/features/channels-view/channels-view.test.tsx`
- `apps/web/src/features/channels-view/primitives/create-channel-detail.test.ts`
- `apps/web/src/lib/queries/channel/browser-test/access.browser.e2e.ts`
- `apps/web/src/lib/queries/channel/browser-test/adapters.ts`
- `apps/web/src/lib/queries/channel/browser-test/harness.tsx`
- `apps/web/src/lib/queries/channel/browser-test/index.html`
- `apps/web/src/lib/queries/channel/browser-test/playwright.config.ts`
- `apps/web/src/lib/queries/channel/browser-test/vite.config.ts`
- `apps/web/src/lib/queries/channel/detail-cache.test.ts`
- `apps/web/src/lib/queries/channel/tests/detail-cache-fixture.ts`

## Prior art

_not recorded_

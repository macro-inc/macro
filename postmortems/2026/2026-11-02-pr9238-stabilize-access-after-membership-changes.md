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
source: enriched
---

# fix(channels): stabilize access after membership changes

[#9238](https://github.com/macro-inc/macro/pull/9238), merged 2026-11-02.

## Symptom

A readable channel could become Conversation unavailable after a membership change, or reappear after the server denied it.

## Root cause

Normalized cache projections could replace the channel's access decision before a completed server result confirmed the change.

## Fix

Channel detail makes completed server results authoritative and runs bounded confirmation when cached membership contradicts them. Unavailable routes subscribe to coordinated refresh so invites and reconnects can restore access.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/channel/detail-cache.test.ts` and `browser-test/access.browser.e2e.ts` cover stale rows, access recovery, and transport failure.

## Prior art

None found.

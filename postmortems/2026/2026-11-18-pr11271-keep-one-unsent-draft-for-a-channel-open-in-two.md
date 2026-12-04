---
pr: 11271
title: "fix(channels): keep one unsent draft for a channel open in two tabs"
date: 2026-11-18
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/primitives/composer-draft.ts"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/attachment-tracker.ts"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/draft.browser.e2e.ts"
  - "apps/web/src/features/channel/Input/browser-test/draft.tsx"
  - "apps/web/src/features/channel/Input/create-input-commands.ts"
  - "apps/web/src/features/channel/Input/create-input-view.ts"
  - "apps/web/src/features/channel/Input/shared-draft.ts"
  - "apps/web/src/features/channel/Input/tests/attachment-tracker.test.ts"
  - "apps/web/src/features/channel/Input/tests/create-input-view.test.ts"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyChannelInput.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): keep one unsent draft for a channel open in two tabs

[#11271](https://github.com/macro-inc/macro/pull/11271), merged 2026-11-18.

## Symptom

The same channel open in two desktop tabs could show stale draft text or attachments, including text already sent from the other tab.

## Root cause

Each composer used its own signals over the same persistence key.

## Fix

`ChannelInput.tsx` and `attachment-tracker.ts` share a reference-counted draft by key through `shared-draft`. Both open composers see the same text, attachments, and send clearing.

## How it was found

_not recorded_

## Prevention

`draft.browser.e2e.ts`, `attachment-tracker.test.ts`, and `create-input-view.test.ts` cover the shared draft.

## Prior art

- [#7246](https://github.com/macro-inc/macro/pull/7246): Fixed when a channel composer clears after sending.

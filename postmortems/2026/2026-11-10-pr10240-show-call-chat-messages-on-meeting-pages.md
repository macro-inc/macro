---
pr: 10240
title: "fix(calls): show call chat messages on meeting pages"
date: 2026-11-10
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Call/chat/browser-test/call-chat.browser.e2e.ts"
  - "apps/web/src/features/channel/Call/chat/browser-test/call-chat.html"
  - "apps/web/src/features/channel/Call/chat/browser-test/call-chat.tsx"
  - "apps/web/src/features/channel/Call/chat/browser-test/playwright.config.ts"
  - "apps/web/src/features/channel/Call/discussion/CallDiscussionContent.tsx"
  - "apps/web/src/features/meetings/meeting-route.tsx"
  - "apps/web/src/features/meetings/views/meeting-channel-host.tsx"
  - "apps/web/src/features/meetings/views/meeting-discussion-host.tsx"
  - "docs/design/call-chat-in-channel.md"
severity: user-facing
source: enriched
---

# fix(calls): show call chat messages on meeting pages

[#10240](https://github.com/macro-inc/macro/pull/10240), merged 2026-11-10.

## Symptom

A meeting participant could send the first call-chat message, but their own panel stayed on “Loading chat…” while others received it.

## Root cause

The meeting route lacked the regular app providers. Only channel discussions used a host wrapper, so rendering the standalone call message threw on missing app state.

## Fix

`meeting-discussion-host.tsx` wraps both discussion kinds. The host creates the discussion inside the required providers.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Call/chat/browser-test/call-chat.browser.e2e.ts` covers desktop and phone rendering with only the meeting page's providers.

## Prior art

None found.

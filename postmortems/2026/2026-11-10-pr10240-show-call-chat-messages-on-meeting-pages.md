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
source: backfilled
---

# fix(calls): show call chat messages on meeting pages

[#10240](https://github.com/macro-inc/macro/pull/10240), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

On a meeting page, a signed-in participant's call chat stays on "Loading chat…" after they send the first message, while the other participants receive it. The meeting page renders without the app's providers, and only a channel call's panel was wrapped in them. A call's own chat also renders app messages, and the first message threw on a missing app-state context, which left the panel stuck in its last state.

## Fix

- Wrap both discussion kinds in the meeting's host, renamed `MeetingDiscussionHost`.
- Have the host create the discussion, so it is built inside the providers instead of outside them.
- Add a backend-free desktop and phone browser test that mounts only the providers a meeting page has, and document it in `apps/web/AGENTS.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/chat/browser-test/call-chat.browser.e2e.ts`
- `apps/web/src/features/channel/Call/chat/browser-test/call-chat.html`
- `apps/web/src/features/channel/Call/chat/browser-test/call-chat.tsx`
- `apps/web/src/features/channel/Call/chat/browser-test/playwright.config.ts`

## Prior art

_not recorded_

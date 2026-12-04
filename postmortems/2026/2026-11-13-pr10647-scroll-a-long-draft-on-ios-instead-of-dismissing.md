---
pr: 10647
title: "fix(composer): scroll a long draft on iOS instead of dismissing the keyboard"
date: 2026-11-13
area: "composer"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/components/app/mobile/SwipeDownDismissKeyboard.test.tsx"
  - "apps/web/src/components/app/mobile/SwipeDownDismissKeyboard.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/features/channel/Input/Layout.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.tsx"
  - "apps/web/src/lib/core/component/ForwardMessageComposer.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(composer): scroll a long draft on iOS instead of dismissing the keyboard

[#10647](https://github.com/macro-inc/macro/pull/10647), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

In the iOS app, dragging down inside the message composer to read back a long draft closed the keyboard and collapsed the composer. The swipe-down-to-dismiss gesture (`SwipeDownDismissKeyboard`) blurs the focused field whenever a downward drag reaches the 20px band above the keyboard. A composer docked to the keyboard sits right on that band, so any drag that scrolled its text back toward the top ended there and dismissed the keyboard.

## Fix

- A drag that starts inside a composer's own text box (a `textarea`, or an element marked `data-composer-scroll`) belongs to that scroll while the text can still scroll up. The dismiss swipe is measured from the point where the text reaches its top, so it dismisses only if the drag keeps going down from there. A negative `scrollTop` while iOS bounces past the top counts as being at the top.
- Drags that start anywhere else (message lists, documents, dialogs) and drafts that don't overflow dismiss exactly as before.
- The touch start state is recorded on every touch, so a gesture never reuses the previous gesture's target.
- Marked the text boxes of the channel, agent, agent block, AI chat, share and inline email reply composers.
- Added tests for the gesture: a swipe from outside the text, scrolling a long draft, reaching the top and continuing, and a draft already at its top. Documented the marker in the mobile rule and the behavior in the channels agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/SwipeDownDismissKeyboard.test.tsx`

## Prior art

_not recorded_

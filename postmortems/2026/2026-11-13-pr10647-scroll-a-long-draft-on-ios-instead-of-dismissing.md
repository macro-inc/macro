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
source: enriched
---

# fix(composer): scroll a long draft on iOS instead of dismissing the keyboard

[#10647](https://github.com/macro-inc/macro/pull/10647), merged 2026-11-13.

## Symptom

Dragging down through a long draft on iOS could close the keyboard and collapse the composer.

## Root cause

`SwipeDownDismissKeyboard` used the band above the keyboard without considering the composer's internal scroll position.

## Fix

`SwipeDownDismissKeyboard.tsx` lets a textarea or `data-composer-scroll` element consume the drag while it can scroll upward. The dismissal distance starts once the scroll reaches the top.

## How it was found

_not recorded_

## Prevention

`SwipeDownDismissKeyboard.test.tsx` covers composer scrolling and keyboard dismissal.

## Prior art

None found.

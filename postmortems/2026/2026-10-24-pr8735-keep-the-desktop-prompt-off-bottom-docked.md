---
pr: 8735
title: "fix(notifications): keep the desktop prompt off bottom-docked composers"
date: 2026-10-24
area: "notifications"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-chat/component/Chat.tsx"
  - "apps/web/src/features/channel/Input/ChannelInputContainer.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-thread/views/email-thread.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(notifications): keep the desktop prompt off bottom-docked composers

[#8735](https://github.com/macro-inc/macro/pull/8735), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

On desktop at 1440×900, the **Enable Browser Notifications** prompt in the bottom-right corner covered the chat composer's **Send message** and **Start dictation** buttons in a DM. A hit test at both buttons landed on the prompt. Walking the other composers at the same size on dev's current bundle turned up more covered controls:

| Surface | Covered controls |
| --- | --- |
| Agent session composer | Model, Effort, Start dictation, Send |
| Email thread inline reply | Discard, Attach, Choose send time, Send email |
| New email with a long body | Attach, Format, Choose send time, Send email |

A short new email, the agents' new-conversation page and Home were clear, because their composers sit mid-page.

## Fix

The fix follows #8707 and #8718: the prompt region already hides while the page holds a surface marked `data-holds-prompts`, and comes back when it closes. On desktop, the surfaces whose controls sit at the bottom of a pane now carry it:

- the channel composer container (`ChannelInputContainer`), which covers channels, DMs and new-message compose
- the agent composers: the agents view session pane's dock, the agent block and the chat block

These are desktop only (`!isTouchDevice()`, matching `FloatRegionOrInline`'s inline branch). On touch they float above the dock, which the phone prompt already clears. The email thread and the email composer, which held prompts only on touch, now hold them on every device.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

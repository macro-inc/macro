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
source: enriched
---

# fix(notifications): keep the desktop prompt off bottom-docked composers

[#8735](https://github.com/macro-inc/macro/pull/8735), merged 2026-10-24.

## Symptom

The desktop browser-notification prompt covered bottom-docked controls in DMs, agent sessions, and email composers.

## Root cause

The affected desktop composer surfaces lacked a `data-holds-prompts` marker, so the corner prompt did not hide when they occupied its space.

## Fix

`ChannelInputContainer.tsx` and the agent and chat composer docks mark their desktop surfaces. The email thread and compose views also hold the prompt while mounted.

## How it was found

Hit tests at 1440 × 900 landed on the prompt instead of the Send and Dictation buttons, and checks found other covered composer controls.

## Prevention

No new regression test added.

## Prior art

- [#8707](https://github.com/macro-inc/macro/pull/8707): Added prompt avoidance for popovers and touch composers.
- [#8718](https://github.com/macro-inc/macro/pull/8718): Extended prompt avoidance to email threads and search on phones.

---
pr: 8736
title: "fix(notifications): keep the desktop prompt off the call controls and chat"
date: 2026-10-24
area: "notifications"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/features/channel/Call/CallOverlay.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(notifications): keep the desktop prompt off the call controls and chat

[#8736](https://github.com/macro-inc/macro/pull/8736), merged 2026-10-24.

## Symptom

The desktop browser notifications prompt could cover a call's Open chat button and
overlap the area used by the call controls and composer.

## Root cause

The notification prompt respected desktop composer holders, but `CallOverlay` did not
mark its bottom control bar as a prompt holder.

## Fix

`apps/web/src/features/channel/Call/CallOverlay.tsx` places `data-holds-prompts` on the
controls on desktop. The prompt waits while the call view is on screen, including when
chat is closed.

## How it was found

A desktop test call showed the prompt covering Open chat.

## Prevention

No new regression test added.

## Prior art

- [#8735](https://github.com/macro-inc/macro/pull/8735): Adds the prompt holder for bottom-docked desktop composers.

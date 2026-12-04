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
source: backfilled
---

# fix(notifications): keep the desktop prompt off the call controls and chat

[#8736](https://github.com/macro-inc/macro/pull/8736), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

#8735 kept the Enable Browser Notifications prompt off the desktop composers docked at the bottom of a pane, but left calls out. In a test call between two dev accounts at 1440×900:
- The prompt in the bottom-right covered the call's **Open chat** button, so the chat couldn't even be opened while the prompt was up.
- **Leave call** sits right at the prompt's left edge.
- Once the chat panel is open, its composer is the panel's last row in the same corner.

## Fix

- `CallOverlay.tsx`: the call's bottom control bar carries `data-holds-prompts` on desktop (`!isTouchDevice()`, as for #8735's composers). The prompt waits while the call view is on screen, whether the chat is open or closed, and returns when the call view closes or the call ends. Phones are unchanged.
- Docs: the persistent-prompt line in `.agents/rules/web/mobile.md` and the notification prompt walkthrough in `docs/agent-guide/settings.md`.

The task asked for the call chat composer. I marked the control bar instead, because it is mounted whenever the chat panel is and also covers the Open chat and Leave call buttons. Marking only the chat composer would have left Open chat covered. The chat panel also stays mounted while closed, so a holder on it would have needed an open-state guard.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

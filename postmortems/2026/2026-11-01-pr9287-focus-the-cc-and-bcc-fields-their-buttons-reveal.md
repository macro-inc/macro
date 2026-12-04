---
pr: 9287
title: "fix(email-compose): focus the Cc and Bcc fields their buttons reveal"
date: 2026-11-01
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys.app.e2e.ts"
  - "apps/web/src/features/email-compose/primitives/cc-bcc-hotkeys.ts"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): focus the Cc and Bcc fields their buttons reveal

[#9287](https://github.com/macro-inc/macro/pull/9287), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

In a new email, clicking **Cc** or **Bcc** showed the field without focusing it. The button unmounts as the field mounts, so focus fell to the page and the next keystrokes ran app shortcuts (navigating to another view, opening the create menu) instead of entering an address. The AI chat's email draft card uses the same layout and had the same problem. Replies and forwards already focused the revealed field.

## Fix

- `primitives/cc-bcc-hotkeys.ts`: the reveal-then-focus step that `Cmd+Shift+C` / `Cmd+Shift+B` already used is now `revealRecipientField`.
- `views/compose-layout.tsx`: the Cc and Bcc buttons call it, so a click, or Enter/Space on the focused button, puts focus in the revealed field. The shortcuts share the same field definitions.
- `browser-test/recipient-hotkeys.app.e2e.ts`: one case per composer (new, reply, reply-all, forward) that clicks Cc and Bcc and types into each.
- `docs/agent-guide/email.md`: the Cc/Bcc walkthrough mentions the buttons.

Proof: in Chromium, on the real composers with the app's hotkey root, main left focus on the page and fired global shortcuts after clicking Cc/Bcc in a new email (Gmail and Outlook inboxes); on this branch typing lands in the field in all 24 click, keyboard, and hide-then-reveal scenarios across new, reply, reply-all, and forward.

Reviewed with sol-loop: 1 round with gpt-6.1-sol. Sol verdict: approved

Created with Claude Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/browser-test/recipient-hotkeys.app.e2e.ts`

## Prior art

_not recorded_

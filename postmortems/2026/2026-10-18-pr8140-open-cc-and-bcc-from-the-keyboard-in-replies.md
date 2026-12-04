---
pr: 8140
title: "fix(email): open Cc and Bcc from the keyboard in replies"
date: 2026-10-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/playwright.app.config.ts"
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys.app.e2e.ts"
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys.html"
  - "apps/web/src/features/email-compose/primitives/cc-bcc-hotkeys.ts"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): open Cc and Bcc from the keyboard in replies

[#8140](https://github.com/macro-inc/macro/pull/8140), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

Cmd+Shift+C opened the Cc field when composing a new email, but not in a reply (Email Polish task: "Cmd+Shift+C should open CC (and Cmd+Shift+B BCC) in replies", Superhuman/Gmail parity).

The Cc/Bcc shortcuts were registered only on the new-email layout's hotkey scope. In a reply, reply-all, or forward, the keys left the reply composer's scope and reached the thread split, where Cmd+Shift+C runs **Copy link** (it copied the thread URL instead) and Cmd+Shift+B is left to the browser.

## Fix

```
keydown (document, capture phase)
  └─ active scope: reply composer (compose-message)  ← now owns shift+cmd+c / shift+cmd+b
       └─ parent: thread split                       ← Copy link / Copy branch name
```

Both composers call one `registerCcBccHotkeys` primitive on their own scope. It reveals the field, then focuses its input once the field has mounted. If the field is already visible, the shortcut just moves focus to it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/browser-test/playwright.app.config.ts`
- `apps/web/src/features/email-compose/browser-test/recipient-hotkeys-fixture.tsx`
- `apps/web/src/features/email-compose/browser-test/recipient-hotkeys.app.e2e.ts`
- `apps/web/src/features/email-compose/browser-test/recipient-hotkeys.html`

## Prior art

_not recorded_

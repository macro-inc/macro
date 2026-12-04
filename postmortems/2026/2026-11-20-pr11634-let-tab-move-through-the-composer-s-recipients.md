---
pr: 11634
title: "fix(email): let Tab move through the composer's recipients, subject and body"
date: 2026-11-20
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/tab-order.app.e2e.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/context/editor-capabilities.ts"
  - "apps/web/src/features/email-compose/views/compose-body.tsx"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/keyboard-focus/keyboardFocusPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tab-indentation/index.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tab-indentation/tabIndentationPlugin.ts"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): let Tab move through the composer's recipients, subject and body

[#11634](https://github.com/macro-inc/macro/pull/11634), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

In the email composers, Tab from the recipients didn't reliably reach the subject or the body ([task](https://macro.com/app/task/01a1f635-f58a-74ac-82c0-68e2d4f11704)):

- The recipient field turned every Tab into Enter while its suggestion menu was open. The main composers keep that menu open even with no rows, so text that matched no one, or text typed while results were loading, kept focus in To on every Tab.
- In a new email the Cc and Bcc buttons sit between To and Subject in the DOM, so Tab took two stops on them first.
- The body took Shift+Tab for outdenting even with nothing to outdent, so Shift+Tab never left it except at the very start.

## Fix

- `RecipientSelector`: Tab still accepts the highlighted row or a complete typed address. With neither, it moves focus on, and the text clears as it does on blur.
- `compose-layout.tsx`: the new email's Cc and Bcc reveal buttons are out of the Tab order. They are still reachable by click and by Cmd+Shift+C / Cmd+Shift+B. The order is To, Cc and Bcc when shown, Subject, then the body; Shift+Tab reverses it.
- Body Shift+Tab outdents while something is indented (or the caret is in code), and otherwise leaves. The check is `$canOutdentSelection` in the tab-indentation plugin.
  - In a new email it goes through `keyboardFocusPlugin`.
  - Replies and forwards register it as their own Tab command, not the builder's `onTab`, because `onTab` disables the builder's tab indentation.
- `compose-body.tsx`: leaving the body outside a split panel used to cancel the key without moving focus. It now keeps the browser's own focus move. `focusSibling` returns `boolean`.
- `tab-order.app.e2e.ts`: backend-free browser test covering the new email, reply and forward composers. 7 of its 10 cases fail without the fix.
- `docs/agent-guide/email.md` describes the Tab order.

Phone layouts are unchanged: the reveal buttons are desktop-only.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/browser-test/tab-order.app.e2e.ts`

## Prior art

_not recorded_

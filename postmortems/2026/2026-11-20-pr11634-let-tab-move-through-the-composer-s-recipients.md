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
source: enriched
---

# fix(email): let Tab move through the composer's recipients, subject and body

[#11634](https://github.com/macro-inc/macro/pull/11634), merged 2026-11-20.

## Symptom

Tab from email recipients could stay in To or stop on Cc and Bcc reveal buttons. Shift+Tab could also stay in the body even when there was nothing to outdent.

## Root cause

`RecipientSelector` consumed Tab whenever suggestions were open. The composer included reveal buttons in the tab order, and the editor claimed Shift+Tab unconditionally.

## Fix

Consume recipient Tab only for a selectable suggestion or complete address and remove the reveal buttons from tab order. Make body focus movement conditional on whether the editor can outdent or the split can move focus.

## How it was found

The backend-free tab-order suite failed seven cases without the change.

## Prevention

`email-compose/browser-test/tab-order.app.e2e.ts` covers keyboard traversal in new messages, replies, and forwards.

## Prior art

None found.

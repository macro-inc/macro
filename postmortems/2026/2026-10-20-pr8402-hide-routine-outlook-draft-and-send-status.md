---
pr: 8402
title: "fix(email): hide routine Outlook draft and send status"
date: 2026-10-20
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/outlook-recovery.browser.e2e.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-message/core/message-operation.ts"
  - "apps/web/src/features/email-message/views/message-operation-recovery.tsx"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "docs/agent-guide/email.md"
  - "docs/design/outlook-email-support.md"
severity: user-facing
source: enriched
---

# fix(email): hide routine Outlook draft and send status

[#8402](https://github.com/macro-inc/macro/pull/8402), merged 2026-10-20.

## Symptom

Outlook inboxes showed routine draft and send progress text, including synchronization and sent confirmation labels.

## Root cause

The email operation description mapped ordinary lifecycle states to visible text, and recovery UI rendered for settled operations.

## Fix

In `message-operation.ts`, routine states return no description, and the recovery view renders only actionable states or errors. The composers show pending submission through their existing send affordance.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8342](https://github.com/macro-inc/macro/pull/8342): Changed the Outlook confirmation lifecycle that feeds these status states.

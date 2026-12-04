---
pr: 13298
title: "fix(email): keep text selected in a message when the thread refreshes"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/browser-test/new-mail.browser.e2e.ts"
  - "apps/web/src/features/block-email/browser-test/new-mail.tsx"
  - "apps/web/src/features/email-message/components/email-message-top-bar.tsx"
  - "apps/web/src/features/email-message/views/email-message-body.tsx"
severity: user-facing
source: enriched
---

# fix(email): keep text selected in a message when the thread refreshes

[#13298](https://github.com/macro-inc/macro/pull/13298), merged 2026-12-03.

## Symptom

Selecting email text could be undone by a thread refresh or read-state change.

## Root cause

The refresh replaced message objects even when body and recipient values were equal. Direct reads caused the static renderer and header rows to rebuild.

## Fix

Message body and recipient reads use value-comparing memos. `email-message-top-bar.tsx` preserves header rows across equal recipient lists.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-email/browser-test/new-mail.browser.e2e.ts` checks that selection survives plain-text and HTML refreshes.

## Prior art

None found.

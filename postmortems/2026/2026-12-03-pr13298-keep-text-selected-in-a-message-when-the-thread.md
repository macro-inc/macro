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
source: backfilled
---

# fix(email): keep text selected in a message when the thread refreshes

[#13298](https://github.com/macro-inc/macro/pull/13298), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A thread refresh (new mail, a read-state change) replaces every message object with an equal copy. Plain-text and Macro-markdown bodies passed the new object's text straight to the static markdown renderer, which re-parsed it and rebuilt the body, clearing any text the reader had selected. Those bodies, and the recipient lists in the message header, now read their values through memos that compare by value, as the HTML body already did. A browser test selects text in a plain-text body and an HTML body, refreshes the thread with and without a read-state change, and checks that the selection survives.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/browser-test/new-mail.browser.e2e.ts`
- `apps/web/src/features/block-email/browser-test/new-mail.tsx`

## Prior art

_not recorded_

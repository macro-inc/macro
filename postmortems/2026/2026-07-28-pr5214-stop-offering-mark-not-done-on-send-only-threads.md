---
pr: 5214
title: "fix(email): stop offering mark-not-done on send-only threads"
date: 2026-07-28
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/BottomReplyButtons.tsx"
  - "apps/web/src/features/block-email/component/Email.tsx"
  - "apps/web/src/features/block-email/component/EmailContext.tsx"
  - "apps/web/src/features/block-email/component/TopBar.tsx"
  - "apps/web/src/features/block-email/util/emailHotkeys.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
severity: user-facing
source: enriched
---

# fix(email): stop offering mark-not-done on send-only threads

[#5214](https://github.com/macro-inc/macro/pull/5214), merged 2026-07-28.

## Symptom

Mark as not done on a send-only thread could add the user's own sent mail to the provider inbox without making the thread appear in the app's inbox.

## Root cause

The UI treated every done thread as reversible. A send-only thread lacks the inbound timestamp required by the Inbox query, while the unarchive operation adds the Inbox label to messages missing it.

## Fix

`EmailContext.tsx`, the email toolbar, reply actions, and keyboard shortcuts gate the operation on whether the thread can return to Inbox. The Soup action in `make-mark-not-done-action.ts` uses the cached thread check from `apps/web/src/lib/queries/email/thread.ts` before unarchiving.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/actions/make-mark-not-done-action.test.ts` adds coverage for the eligibility check in the list action.

## Prior art

None found.

---
pr: 5044
title: "fix(email): open search thread results at latest message expanded"
date: 2026-07-20
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/Email.tsx"
  - "apps/web/src/features/next-soup/utils.ts"
severity: user-facing
source: enriched
---

# fix(email): open search thread results at latest message expanded

[#5044](https://github.com/macro-inc/macro/pull/5044), merged 2026-07-20.

## Symptom

Clicking an email thread row in search could open an older matched message with all message bodies collapsed.

## Root cause

The row click path in `next-soup/utils.ts` promoted the row's snippet hit to a message target. Email only expanded messages that were last, unread or explicitly expanded.

## Fix

Skip the snippet fallback for plain email row clicks so they use the thread's default first-unread or latest-message navigation. In `Email.tsx`, explicitly expand a targeted message before scrolling when a specific hit was clicked.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

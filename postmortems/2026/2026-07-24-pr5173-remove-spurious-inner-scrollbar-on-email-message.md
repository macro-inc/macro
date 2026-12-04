---
pr: 5173
title: "fix(email): remove spurious inner scrollbar on email message bodies"
date: 2026-07-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/EmailMessageBody.tsx"
severity: user-facing
source: enriched
---

# fix(email): remove spurious inner scrollbar on email message bodies

[#5173](https://github.com/macro-inc/macro/pull/5173), merged 2026-07-24.

## Symptom

Some email bodies showed a second vertical scrollbar inside the thread scroll area.

## Root cause

The fit-to-width effect in `EmailMessageBody.tsx` set `overflow: auto` on messages that already fit. Hidden overflow inside the HTML could then become a separate scroll area.

## Fix

The fitting branch keeps the wrapper's existing overflow styling when no scaling is needed. The width measurement and wide-message scaling still handle messages that need to shrink.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2146](https://github.com/macro-inc/macro/pull/2146): Added the fit-to-width effect whose overflow setting produced the inner scrollbar.

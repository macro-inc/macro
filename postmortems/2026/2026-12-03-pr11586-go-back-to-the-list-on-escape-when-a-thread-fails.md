---
pr: 11586
title: "fix(email): go back to the list on Escape when a thread fails to load"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailDetailView.test.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
severity: user-facing
source: enriched
---

# fix(email): go back to the list on Escape when a thread fails to load

[#11586](https://github.com/macro-inc/macro/pull/11586), merged 2026-12-03.

## Symptom

Pressing Escape on an email thread's load-error page did not return to the list.

## Root cause

The thread registered its Escape action only after its content mounted.

## Fix

`EmailDetailView.tsx` registers Escape when the route mounts. When thread content is present, its own cancel handler runs before list navigation.

## How it was found

Native end-to-end runs showed Escape leave the failed thread route in place after HTTP 404 and while offline.

## Prevention

`apps/web/src/features/email-view/components/EmailDetailView.test.tsx` adds coverage for Escape on the error route.

## Prior art

- [#7032](https://github.com/macro-inc/macro/pull/7032): Earlier fix for returning from an open thread through Escape.

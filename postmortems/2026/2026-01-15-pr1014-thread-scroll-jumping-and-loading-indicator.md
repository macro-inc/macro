---
pr: 1014
title: "fix(email): thread scroll jumping and loading indicator"
date: 2026-01-15
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/EmailContext.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
  - "js/app/packages/core/component/FloatingInputLoader.tsx"
severity: user-facing
source: enriched
---

# fix(email): thread scroll jumping and loading indicator

[#1014](https://github.com/macro-inc/macro/pull/1014), merged 2026-01-15.

## Symptom

Refetching an email thread could jump the scroll position and remove focus from an open draft. The message loader also appeared after draft edits.

## Root cause

`MessageList.tsx` used identity-based `For` rendering for refreshed message objects, and `EmailContext.tsx` exposed the query's broad `isFetching` state.

## Fix

Render email messages with Solid's `Index` so stable positions retain their existing inputs as values refresh. Limit the loader to initial loading and next-page requests, and move it to the top of `Email.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#770](https://github.com/macro-inc/macro/pull/770): Addressed earlier scroll jumping and suspense behavior in the email thread view.

---
pr: 7041
title: "fix(email): stars flashing during row actions"
date: 2026-09-26
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/primitives/row-action-state.test.tsx"
  - "apps/web/src/features/email-view/primitives/row-action-state.ts"
severity: user-facing
source: enriched
---

# fix(email): stars flashing during row actions

[#7041](https://github.com/macro-inc/macro/pull/7041), merged 2026-09-26.

## Symptom

Starring or unstarring one email briefly dimmed every visible star.

## Root cause

`EmailList` passed a shared pending boolean to the row controls.

## Fix

`row-action-state.ts` tracks the pending row ID, and `EmailList.tsx` dims only that row. The helper prevents overlapping writes and releases the guard after failure.

## How it was found

A browser check reproduced all stars dimming. A component test reproduced an unrelated star becoming disabled.

## Prevention

`apps/web/src/features/email-view/primitives/row-action-state.test.tsx` covers other rows, overlapping writes, and recovery.

## Prior art

- [#7036](https://github.com/macro-inc/macro/pull/7036): preceding change to the email row action flow.

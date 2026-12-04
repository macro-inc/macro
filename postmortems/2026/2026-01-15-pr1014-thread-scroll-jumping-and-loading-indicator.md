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
source: backfilled
---

# fix(email): thread scroll jumping and loading indicator

[#1014](https://github.com/macro-inc/macro/pull/1014), merged 2026-01-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes an issue where refetching of data would cause the messages list to rerender and cause scroll jumping and loss of input focus on drafts. Also, this updates the `isFetching` state to only occur during the initial load and when subsequent pages are fetched instead of anytime data is being fetched. This stops the loading indicator from showing after draft edits.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

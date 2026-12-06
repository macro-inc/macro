---
pr: 389
title: "fix: dedupe email senders names"
date: 2025-12-01
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix: dedupe email senders names

[#389](https://github.com/macro-inc/macro/pull/389), merged 2025-12-01.

## Symptom

An email thread row could show the same participant label more than once.

## Root cause

The participant-name reducer in `EntityWithEverything.tsx` appended a name for each participant address, including addresses that resolved to the same display label.

## Fix

 `EntityWithEverything` puts the resolved labels into a `Set` before returning an array. It retains the existing name fallback order and skips the signed-in user's address.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#124](https://github.com/macro-inc/macro/pull/124): corrected which participant names appear on email rows.

---
pr: 385
title: "fix: sender field for soup emails falls back to email address"
date: 2025-12-01
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix: sender field for soup emails falls back to email address

[#385](https://github.com/macro-inc/macro/pull/385), merged 2025-12-01.

## Symptom

A Soup email row could show a blank sender if neither display names nor a sender name were available.

## Root cause

The sender expression in `EntityWithEverything.tsx` stopped at `senderName` when `displayedNames()` returned no value.

## Fix

Extend the fallback chain in `EntityWithEverything.tsx` to use the local part of `senderEmail`. Keep the available names ahead of that fallback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#124](https://github.com/macro-inc/macro/pull/124): Changed whose names the same email list rows display.

---
pr: 551
title: "fix: show *attached items* for empty string"
date: 2025-12-11
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix: show *attached items* for empty string

[#551](https://github.com/macro-inc/macro/pull/551), merged 2025-12-11.

## Symptom

A notification with empty message content displayed a blank preview in place of the attached items label.

## Root cause

`NotificationRow` in `EntityWithEverything.tsx` returned early for any falsy `metadata.messageContent`.

## Fix

Changed the guard to check for `undefined`. Empty strings reach the branch that renders the attached items label.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 10879
title: "fix(auth): fill missing theme keys and templates when setting the sign-in message"
date: 2026-11-16
area: "auth"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/README.md"
  - "infra/stacks/fusionauth-instance/update-theme-message.ts"
severity: internal
source: backfilled
---

# fix(auth): fill missing theme keys and templates when setting the sign-in message

[#10879](https://github.com/macro-inc/macro/pull/10879), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The sign-in message updater failed on a theme copied before a FusionAuth upgrade: FusionAuth rejects any save of a theme that lacks a message key or page template its version requires, even a save that changes nothing. The updater now adds whatever the theme lacks, unchanged from FusionAuth's built-in theme, in the same patch as the message, and its preview lists each key and template it would add. Existing entries and templates are never modified, and a complete theme gets the same one-line patch as before.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

---
pr: 3099
title: "fix(email): prevent post-send and post-delete draft resurrection"
date: 2026-05-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): prevent post-send and post-delete draft resurrection

[#3099](https://github.com/macro-inc/macro/pull/3099), merged 2026-05-06.

## Symptom

Sending or deleting a draft reply could leave behind a newly saved draft after the action completed.

## Root cause

`BaseInput.tsx` could leave a debounced autosave queued across send or delete. Resetting the form and editor during send could schedule another save.

## Fix

The reply composer guards autosave with pending-send and pending-deletion state and clears deferred saves as those operations complete. It also clears the timer on cleanup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

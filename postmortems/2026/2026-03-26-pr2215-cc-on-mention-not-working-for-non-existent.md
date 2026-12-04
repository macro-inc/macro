---
pr: 2215
title: "fix(email): CC on mention not working for non-existent contacts"
date: 2026-03-26
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: backfilled
---

# fix(email): CC on mention not working for non-existent contacts

[#2215](https://github.com/macro-inc/macro/pull/2215), merged 2026-03-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When mentioning a user in an email thread reply, the auto-add-to-CC logic silently failed if the mentioned user was not already in recipientOptions() (contacts, thread participants, or augmented recipients). This could happen due to async data not having loaded yet.

Instead of requiring a match in recipientOptions(), we now fall back to constructing an EmailRecipient directly from the mention email using convertContactInfoToEmailRecipient, ensuring the CC add always succeeds.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

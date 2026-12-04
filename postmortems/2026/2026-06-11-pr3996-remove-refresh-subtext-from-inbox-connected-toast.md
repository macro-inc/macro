---
pr: 3996
title: "fix(email): remove refresh subtext from inbox connected toast"
date: 2026-06-11
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/EmailAuth.tsx"
severity: user-facing
source: enriched
---

# fix(email): remove refresh subtext from inbox connected toast

[#3996](https://github.com/macro-inc/macro/pull/3996), merged 2026-06-11.

## Symptom

The inbox connection confirmation told users to refresh to see synced messages.

## Root cause

`EmailLinkCallback` hard-coded that instruction in the success toast's subtext.

## Fix

Remove the subtext in `EmailAuth.tsx`. The toast now displays only the inbox-connected confirmation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

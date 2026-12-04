---
pr: 629
title: "fix(email): Email compose and reply styling issues"
date: 2025-12-15
area: "email"
crates: []
paths:
  - "js/app/packages/block-channel/component/FormatRibbon.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/ComposeEmailInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): Email compose and reply styling issues

[#629](https://github.com/macro-inc/macro/pull/629), merged 2025-12-15.

## Symptom

The email reply formatting ribbon extended outside its bounds. The send dropdown also had styling issues.

## Root cause

In `FormatRibbon.tsx`, the full-width ribbon applied `-ml-3` to every use, including the email reply input.

## Fix

Make the ribbon's extra class optional and apply the negative margin explicitly in `ComposeEmailInput.tsx`. Update the adjacent dropdown styling in `BaseInput.tsx` and label the action “Send & done.”

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 1088
title: "fix[email]: condense long recipient list"
date: 2026-01-20
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix[email]: condense long recipient list

[#1088](https://github.com/macro-inc/macro/pull/1088), merged 2026-01-20.

## Symptom

Long recipient lists took more than one line in the email composer.

## Root cause

`RecipientList` in `js/app/packages/block-email/component/BaseInput.tsx` did not limit recipient rendering to the available width.

## Fix

Replace it with `TruncatedRecipientList`, which measures the available space and keeps the names that fit on one line. Show the remaining count with a “more” suffix.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

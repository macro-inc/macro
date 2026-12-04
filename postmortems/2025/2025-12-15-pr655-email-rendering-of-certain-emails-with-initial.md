---
pr: 655
title: "fix[email]: rendering of certain emails with initial style tags"
date: 2025-12-15
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
  - "js/app/packages/block-email/util/parseEmailHTML.ts"
  - "js/app/packages/block-email/util/prepareEmailBody.ts"
severity: user-facing
source: backfilled
---

# fix[email]: rendering of certain emails with initial style tags

[#655](https://github.com/macro-inc/macro/pull/655), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Emails with initial style tags were not being rendered correctly. Now they are. As an additional benefit we now support `@media (prefers-color-scheme)` rendering in emails, which gmail and superhuman do not.

BEFORE:



AFTER:

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

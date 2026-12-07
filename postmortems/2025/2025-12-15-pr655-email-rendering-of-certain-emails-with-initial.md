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
source: enriched
---

# fix[email]: rendering of certain emails with initial style tags

[#655](https://github.com/macro-inc/macro/pull/655), merged 2025-12-15.

## Symptom

Emails with leading style tags rendered incorrectly.

## Root cause

The email HTML paths returned body HTML after DOM parsing, dropping style elements the parser had put in the head.

## Fix

Preserve head styles in `js/app/packages/block-email/util/parseEmailHTML.ts` and `EmailMessageBody.tsx`, including when the quoted reply is removed. Carry those styles into quoted content in `js/app/packages/block-email/util/prepareEmailBody.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

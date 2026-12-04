---
pr: 601
title: "fix[email]: sending emails with appended replies"
date: 2025-12-15
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/util/prepareEmailBody.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "js/app/packages/lexical-core/tests/classedBlock.test.ts"
  - "js/app/packages/lexical-core/transformers/classedBlock.ts"
  - "js/app/packages/lexical-core/transformers/index.ts"
severity: user-facing
source: backfilled
---

# fix[email]: sending emails with appended replies

[#601](https://github.com/macro-inc/macro/pull/601), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

If the user appended thread replies in the email input, these appended replies would get included in `macro_body`, and then would be preferentially displayed in the email message body. This is incorrect: we want appended replies to be hidden behind ellipsis button.

To accomplish this I created a Lexical transformer for the `macro-quote` nodes that we use for appended replies. This allows us to serialize the `macro-quote` nodes to markdown, allowing us to remove them from `macro-body`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/lexical-core/tests/classedBlock.test.ts`

## Prior art

_not recorded_

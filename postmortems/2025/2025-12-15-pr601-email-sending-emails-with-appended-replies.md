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
source: enriched
---

# fix[email]: sending emails with appended replies

[#601](https://github.com/macro-inc/macro/pull/601), merged 2025-12-15.

## Symptom

Appended thread replies appeared inline when reading a sent email instead of staying behind the ellipsis.

## Root cause

`BaseInput.tsx` sent the composer's Markdown directly as `body_macro`. `EmailMessageBody.tsx` preferred that field, including its appended reply, when rendering the message.

## Fix

`classedBlock.ts` adds a transformer that serializes appended quotes as `<macro-quote>` blocks. `BaseInput.tsx` now sends `prepareMacroBody` output, which strips those blocks from the Markdown. `prepareEmailBody.ts` preserves the quoted HTML and avoids appending a duplicate when `.macro_quote` already exists.

## How it was found

_not recorded_

## Prevention

`js/app/packages/lexical-core/tests/classedBlock.test.ts` covers the classed block transformer, including serialization of an appended quote.

## Prior art

None found.

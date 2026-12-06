---
pr: 477
title: "fix(lexical): add parser for m-links in plaintext"
date: 2025-12-08
area: "lexical"
crates: []
paths:
  - "js/app/packages/lexical-core/tests/mentions.test.ts"
  - "js/app/packages/lexical-core/utils/mentions.ts"
  - "js/app/packages/lexical-core/utils/parsers.ts"
  - "js/app/packages/lexical-core/vitest.config.ts"
severity: user-facing
source: enriched
---

# fix(lexical): add parser for m-links in plaintext

[#477](https://github.com/macro-inc/macro/pull/477), merged 2025-12-08.

## Symptom

Notifications did not render unfurled links as readable plain text.

## Root cause

In `lexical-core/utils/mentions.ts`, `markdownToPlainText` replaced mention tags without parsing `m-link` tags.

## Fix

Extract the mention parsers into `lexical-core/utils/parsers.ts` and add `parseLinks` for unfurled links. Run the link parser during Markdown-to-plain-text conversion.

## How it was found

_not recorded_

## Prevention

Add parser tests in `lexical-core/tests/mentions.test.ts` for extracting mention fields and handling malformed or incomplete payloads.

## Prior art

- [#285](https://github.com/macro-inc/macro/pull/285): Added mention-tag parsing to the same browser notification text conversion.

---
pr: 9567
title: "fix(markdown): render document mentions that omit documentName"
date: 2026-11-04
area: "markdown"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/features/block-agent/browser-test/mentions.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/mentions.tsx"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/tests/document-mention-without-name.test.ts"
  - "packages/lexical-core/transformers/mentions.ts"
severity: user-facing
source: enriched
---

# fix(markdown): render document mentions that omit documentName

[#9567](https://github.com/macro-inc/macro/pull/9567), merged 2026-11-04.

## Symptom

Agent responses could show Unknown Item chips for otherwise valid calendar, email, call, channel, or document references.

## Root cause

The mention and card transformers in `packages/lexical-core/transformers/mentions.ts` required the cached `documentName`, even when identity fields were present.

## Fix

Default the name to an empty string while keeping the required ID and card block type. The rendered chip can resolve its live name.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/document-mention-without-name.test.ts` checks import, and `block-agent/browser-test/mentions.browser.e2e.ts` checks the rendered chip types.

## Prior art

- [#9452](https://github.com/macro-inc/macro/pull/9452): Allowed user mentions with an ID and no cached name.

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
source: backfilled
---

# fix(markdown): render document mentions that omit documentName

[#9567](https://github.com/macro-inc/macro/pull/9567), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

An agent briefing over this week's calls rendered every chip as **Unknown Item**. The agent wrote mentions such as `{"documentId":"…","blockName":"calendar","blockParams":{}}` and left out the empty `documentName` its instructions show. The lexical-core importer required that field, so every chip failed to parse: calendar events, emails, calls, channels and docs alike. Entity type resolution was fine. Every `blockName` in the session was valid.

## Fix

- `I_DOCUMENT_MENTION` requires only `documentId`, and `I_DOCUMENT_CARD` requires `documentId` and `blockName`. A missing `documentName` imports as `''`. It is only a cached label, and the chip replaces it with the live name (the prompt already tells agents to send `""`).
- A lexical-core regression test uses the session's exact payloads.
- A desktop/phone check in the block-agent mentions browser fixture (`?unnamed`).
- A lexical-core `AGENTS.md` gotcha.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/browser-test/mentions.browser.e2e.ts`
- `apps/web/src/features/block-agent/browser-test/mentions.tsx`
- `packages/lexical-core/tests/document-mention-without-name.test.ts`

## Prior art

_not recorded_

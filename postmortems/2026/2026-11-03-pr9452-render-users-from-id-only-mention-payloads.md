---
pr: 9452
title: "fix(mentions): render users from id-only mention payloads"
date: 2026-11-03
area: "mentions"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/user-mentions.browser.e2e.ts"
  - "docs/agent-guide/channels.md"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/tests/internal-transformer-fallbacks.test.ts"
  - "packages/lexical-core/transformers/mentions.ts"
severity: user-facing
source: enriched
---

# fix(mentions): render users from id-only mention payloads

[#9452](https://github.com/macro-inc/macro/pull/9452), merged 2026-11-03.

## Symptom

A Markdown user mention containing only a valid human user ID rendered as “Unknown User.”

## Root cause

The importer in `packages/lexical-core/transformers/mentions.ts` required email metadata before the renderer could resolve a name.

## Fix

Derive missing email metadata from valid human user IDs. Reuse the existing display-name lookup and fallback, and keep the unknown label for unusable identities.

## How it was found

_not recorded_

## Prevention

Add transformer cases in `packages/lexical-core/tests/internal-transformer-fallbacks.test.ts` and browser tests in `user-mentions.browser.e2e.ts`.

## Prior art

None found.

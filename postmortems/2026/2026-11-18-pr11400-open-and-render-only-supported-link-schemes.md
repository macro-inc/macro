---
pr: 11400
title: "fix(markdown): open and render only supported link schemes"
date: 2026-11-18
area: "markdown"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.browser.e2e.ts"
  - "apps/web/src/lib/core/util/url.test.ts"
  - "apps/web/src/lib/core/util/url.ts"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/README.md"
  - "packages/lexical-core/nodes/BookingLinkMentionNode.ts"
  - "packages/lexical-core/nodes/PullRequestMentionNode.ts"
  - "packages/lexical-core/tests/link-schemes.test.ts"
  - "packages/lexical-core/transformers/classedBlock.ts"
  - "packages/lexical-core/transformers/customTransformers.ts"
  - "packages/lexical-core/transformers/tables.ts"
  - "packages/lexical-core/transformers/transformers.ts"
  - "packages/lexical-core/utils/link-url.ts"
severity: user-facing
source: enriched
---

# fix(markdown): open and render only supported link schemes

[#11400](https://github.com/macro-inc/macro/pull/11400), merged 2026-11-18.

## Symptom

Rendered messages or documents could expose saved links with unsupported URL schemes.

## Root cause

Markdown import, custom link import, and saved Lexical JSON could reach static rendering without equivalent URL validation.

## Fix

Share URL scheme validation in `packages/lexical-core/utils/link-url.ts` and apply it in importers, `StaticMarkdown`, and `openExternalUrl`. Render disallowed saved links as text.

## How it was found

_not recorded_

## Prevention

Add importer cases in `packages/lexical-core/tests/link-schemes.test.ts`, static rendering in `StaticMarkdown.test.tsx`, and platform open coverage in `url.test.ts`.

## Prior art

None found.

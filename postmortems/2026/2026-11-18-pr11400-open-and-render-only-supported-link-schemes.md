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
source: backfilled
---

# fix(markdown): open and render only supported link schemes

[#11400](https://github.com/macro-inc/macro/pull/11400), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Saved content keeps a link's URL exactly as it was written. Three paths turned a URL with any scheme into a link:

- the Markdown importer, through Lexical's `LINK` transformer;
- the `m-link` importer;
- Lexical JSON, which skips the importers entirely.

The static renderer and `openExternalUrl` then used the stored URL as is. Lexical's `LinkNode` already limits what an editor link opens to http, https, mailto, sms and tel, but rendered messages and documents didn't apply the same limit.

## Fix

- `packages/lexical-core/utils/link-url.ts` adds `LINK_PROTOCOLS` (Lexical's set) and `isAllowedLinkUrl`.
  - `isAllowedLinkUrl` resolves a URL the way a browser resolves an href, then accepts one of those schemes or a relative URL.
- `m-link` and Markdown links to any other URL now import as plain text.
  - The Markdown check is `MARKDOWN_LINK`, which lives in a new `STANDARD_TRANSFORMERS`.
  - `STANDARD_TRANSFORMERS` replaces Lexical's `TRANSFORMERS` in every set, including table cells and classed blocks.
- Pull request mentions loaded from JSON drop a URL outside the set. Booking link mentions rebuild it from the profile id.
- `StaticMarkdown` renders a saved link whose URL fails the check as plain text, not as an anchor.
- `openExternalUrl` refuses a URL that isn't a link scheme, a relative URL or `x-apple.systempreferences:`.
  - The check runs on every platform, before any interceptor.
  - `x-apple.systempreferences:` stays allowed because the call media help opens it.
  - Custom app schemes are now refused here. No current caller passes one, and a future caller can add its scheme to `OPENABLE_PROTOCOLS`.
- Editor link nodes are unchanged. Lexical already writes a safe `href` for them, and opening one goes through `openExternalUrl`.
- New tests:
  - lexical-core import tests across the transformer sets and mention nodes;
  - `url.test.ts` across platforms;
  - `StaticMarkdown.test.tsx` for saved Lexical JSON;
  - a case in the message links browser suite.
- Docs updated: the lexical-core README and `AGENTS.md`, `apps/web/AGENTS.md`, and the browser-test README.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.browser.e2e.ts`
- `apps/web/src/lib/core/util/url.test.ts`
- `packages/lexical-core/tests/link-schemes.test.ts`

## Prior art

_not recorded_

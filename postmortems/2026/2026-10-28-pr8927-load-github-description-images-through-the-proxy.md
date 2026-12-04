---
pr: 8927
title: "fix(block-pr): load GitHub description images through the proxy"
date: 2026-10-28
area: "block-pr"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "apps/web/src/lib/core/util/imageProxy.test.ts"
  - "apps/web/src/lib/core/util/imageProxy.ts"
  - "docs/agent-guide/pull-requests.md"
severity: user-facing
source: enriched
---

# fix(block-pr): load GitHub description images through the proxy

[#8927](https://github.com/macro-inc/macro/pull/8927), merged 2026-10-28.

## Symptom

Screenshots in pull request descriptions could show an image-not-found error.

## Root cause

`MarkdownImage` used remote URLs directly. GitHub blob image redirects were blocked by the app's cross-origin loading policy.

## Fix

`apps/web/src/lib/core/util/imageProxy.ts` normalizes GitHub image links to the raw host and routes external images through the existing image proxy. `MarkdownImage.tsx` uses the helper when displaying remote images.

## How it was found

A teammate reported missing screenshots in a pull request description.

## Prevention

`MarkdownImage.test.tsx` and `imageProxy.test.ts` cover display URL generation and the image decorator.

## Prior art

- [#5727](https://github.com/macro-inc/macro/pull/5727): Earlier use of the same proxy for remote integration icons.

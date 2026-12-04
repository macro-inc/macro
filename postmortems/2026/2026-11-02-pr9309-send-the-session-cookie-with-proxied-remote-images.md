---
pr: 9309
title: "fix(markdown): send the session cookie with proxied remote images"
date: 2026-11-02
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "apps/web/src/lib/core/component/Lightbox/createImageActions.test.ts"
  - "apps/web/src/lib/core/component/Lightbox/createImageActions.ts"
  - "apps/web/src/lib/core/util/imageProxy.test.ts"
  - "apps/web/src/lib/core/util/imageProxy.ts"
severity: user-facing
source: enriched
---

# fix(markdown): send the session cookie with proxied remote images

[#9309](https://github.com/macro-inc/macro/pull/9309), merged 2026-11-02.

## Symptom

Remote Markdown images could show This image could not be found when the image proxy lived on another origin.

## Root cause

`MarkdownImage` sent an anonymous image request, omitting the session cookie the proxy required.

## Fix

`MarkdownImage.tsx` uses credentialed loading for image proxy URLs. `createImageActions.ts` also handles proxy credentials when retrieving an image, using `isImageProxyUrl` to identify that path.

## How it was found

A cross-origin browser reproduction showed a 401 for anonymous loading and success with credentials.

## Prevention

`MarkdownImage.test.tsx`, `createImageActions.test.ts`, and `imageProxy.test.ts` cover proxy URL detection and credential handling.

## Prior art

- [#8927](https://github.com/macro-inc/macro/pull/8927): Moved pull request description images onto the authenticated proxy.

---
pr: 11474
title: "fix(markdown): load proxied images in the desktop app through the native session"
date: 2026-11-19
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.native.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "apps/web/src/lib/core/util/nativeImageSrc.ts"
  - "docs/agent-guide/pull-requests.md"
severity: user-facing
source: enriched
---

# fix(markdown): load proxied images in the desktop app through the native session

[#11474](https://github.com/macro-inc/macro/pull/11474), merged 2026-11-19.

## Symptom

Screenshots in pull request descriptions and other proxied markdown images could appear
broken in the desktop app.

## Root cause

The webview image request did not carry the native HTTP jar's session cookie, so the
authenticated proxy returned HTTP 401.

## Fix

`apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx`
uses `createNativeImageSrc` from `apps/web/src/lib/core/util/nativeImageSrc.ts`. The
native path fetches proxy images with `platformFetch` and displays a blob URL that it
releases on replacement or teardown.

## How it was found

The same pull request images rendered on the web, while an unauthenticated proxy request
reproduced HTTP 401.

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.native.test.tsx`
covers native fetch, blob cleanup, HTTP 401, public media, and cancellation.

## Prior art

- [#8927](https://github.com/macro-inc/macro/pull/8927): Routes pull request description images through the proxy.
- [#9309](https://github.com/macro-inc/macro/pull/9309): Also fixes session cookie delivery for proxied markdown images.

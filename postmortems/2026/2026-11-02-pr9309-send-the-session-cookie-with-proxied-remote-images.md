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
source: backfilled
---

# fix(markdown): send the session cookie with proxied remote images

[#9309](https://github.com/macro-inc/macro/pull/9309), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Remote markdown images load through the image proxy, which authenticates by session cookie. The `` kept `crossorigin="anonymous"`, and an anonymous cross-origin request sends no cookies. Wherever the proxy lives on another origin than the app (production's gateway), it answered 401 and every proxied image showed "This image could not be found". That includes GitHub PR description screenshots and GIFs, which #8927 moved onto the proxy. Local stacks serve the proxy on the app's own origin, which hid the problem.

Reproduced in headless Chrome with a page on one origin loading the real proxy on another, with the signed-in cookie present:

| `` mode | Cookie sent | Status |
| --- | --- | --- |
| `anonymous` (before) | no | 401 |
| `use-credentials` (after) | yes | 200 `image/gif` |

## Fix

- `MarkdownImage` uses `crossorigin="use-credentials"` for proxied URLs. The gateway's CORS layer already allows the app origins with credentials. Other images, including static files, keep `anonymous`.
- The Lightbox copy/download fetch sends `credentials: 'include'` for proxied URLs, for the same reason.
- `isImageProxyUrl` in `imageProxy.ts` decides both. Tests cover the attribute, the fetch options, and the helper.

Macro tasks:
- MACRO-4515

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.test.tsx`
- `apps/web/src/lib/core/component/Lightbox/createImageActions.test.ts`
- `apps/web/src/lib/core/util/imageProxy.test.ts`

## Prior art

_not recorded_

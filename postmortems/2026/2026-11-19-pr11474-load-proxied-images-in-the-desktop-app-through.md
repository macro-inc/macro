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
source: backfilled
---

# fix(markdown): load proxied images in the desktop app through the native session

[#11474](https://github.com/macro-inc/macro/pull/11474), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Screenshots in PR descriptions (and other remote images in markdown) show as broken in the desktop app.

## Fix

In the native apps, `MarkdownImage` now fetches image-proxy URLs through `platformFetch`, which carries the session from the native HTTP cookie jar, and shows them from a blob URL (revoked on change or unmount). The browser path is unchanged.

## How it was found

_not recorded_

## Prevention

Added `MarkdownImage.native.test.tsx` (native fetch → blob URL and revoke on unmount, broken-image state on a 401, public media untouched, superseded fetch aborted); it fails on main and passes here. Existing MarkdownImage, imageProxy and ImageActions tests pass; `just check` and `bun type-check` pass. Not run in a built desktop app on this Linux machine; the native transport is the same `platformFetch` path email images already use on desktop.

## Prior art

_not recorded_

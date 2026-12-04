---
pr: 640
title: "fix(md): remove regex single line md in favor of lexical mutation, turn off launcher pc noise grid for now"
date: 2025-12-15
area: "md"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/utils.ts"
severity: user-facing
source: enriched
---

# fix(md): remove regex single line md in favor of lexical mutation, turn off launcher pc noise grid for now

[#640](https://github.com/macro-inc/macro/pull/640), merged 2025-12-15.

## Symptom

Launcher canvas usage could prevent the color picker and other WebGL views from obtaining a context.

## Root cause

The launcher rendered a noise canvas per menu item and those canvases were not collected quickly enough. Single-line Markdown also used `firstLineMarkdown` to transform raw text before parsing.

## Fix

Disable the launcher noise grid in `Launcher.tsx`. In `StaticMarkdown.tsx`, replace the raw text rewrite with `forceSingleLine` from `LexicalMarkdown/utils.ts`, which works on parsed editor nodes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#220](https://github.com/macro-inc/macro/pull/220): Earlier fix to single-line code previews in Soup.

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
source: backfilled
---

# fix(block-pr): load GitHub description images through the proxy

[#8927](https://github.com/macro-inc/macro/pull/8927), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Opening a GitHub pull request in Macro showed **"This image could not be found."** for every screenshot in the description. Chaitanya caught it on #8807: the body uses `https://github.com/…/blob/…png?raw=true` links. Those are HTML redirects, so the app's COEP plus `crossorigin=anonymous` blocks the load.

MACRO-4178

[GitHub block with missing PR screenshots](https://cursor.com/agents/bc-b6d3f533-ec95-41d2-ba46-057410c05f27/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fgithub-block-images-before.png)

## Fix

```

        │
        ├─ githubRawImageUrl → raw.githubusercontent.com/org/repo/branch/shot.png
        └─ proxyImageUrl     → /image-proxy/proxy?url=…   (CORP: cross-origin)
```

Same proxy Pipedream icons already use. Non-HTTP(S) URLs stay unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.test.tsx`
- `apps/web/src/lib/core/util/imageProxy.test.ts`

## Prior art

_not recorded_

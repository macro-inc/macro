---
pr: 6935
title: "fix(core): - mount debug-routes, fix(agents): better invert colors for light mode chat bubbles"
date: 2026-09-24
area: "core"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/app-routes.ts"
  - "apps/web/src/components/app/split-layout/split-router/debug-routes.ts"
  - "apps/web/src/components/app/split-layout/tests/app-route-isolation.test.ts"
  - "apps/web/src/components/ui/components/InvertUtil.docs.tsx"
  - "apps/web/src/components/ui/components/InvertUtil.tsx"
  - "apps/web/src/components/ui/components/UserMessageBubble.tsx"
  - "apps/web/src/components/ui/components/invert-demo/InvertedMarkdown.tsx"
  - "apps/web/src/components/ui/components/invert-demo/inverted-markdown.md"
  - "apps/web/src/components/ui/index.ts"
  - "apps/web/src/index.css"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(core): - mount debug-routes, fix(agents): better invert colors for light mode chat bubbles

[#6935](https://github.com/macro-inc/macro/pull/6935), merged 2026-09-24.

## Symptom

Debug routes were unavailable through the split router, and light-mode agent bubbles had
contrast issues.

## Root cause

The split route table omitted debug routes. The bubble applied fixed foreground and
background classes that did not supply a contrasting semantic palette to its contents.

## Fix

`apps/web/src/components/app/split-layout/split-router/app-routes.ts` mounts debug
routes. `apps/web/src/components/ui/components/UserMessageBubble.tsx` wraps light-mode
bubbles in `InvertUtil` so descendants inherit the inverted palette, and uses a surface
layer in dark mode.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/tests/app-route-isolation.test.ts` adds
coverage for the debug routes.

## Prior art

None found.

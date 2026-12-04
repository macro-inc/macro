---
pr: 6428
title: "fix(channel): fix reply target routing, nits for preview cards, disallow same block in preview and split"
date: 2026-09-15
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutUrlSync.test.ts"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ReplyTarget.tsx"
  - "apps/web/src/lib/core/orchestrator.test.tsx"
  - "apps/web/src/lib/core/orchestrator.tsx"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/documents.md"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: backfilled
---

# fix(channel): fix reply target routing, nits for preview cards, disallow same block in preview and split

[#6428](https://github.com/macro-inc/macro/pull/6428), merged 2026-09-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **chg to ask macro**
- **fix(channel): fix reply target routing, nits for preview cards, disallow same block in preview and split**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/layoutManager.test.ts`
- `apps/web/src/components/app/split-layout/tests/layoutUrlSync.test.ts`
- `apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts`
- `apps/web/src/lib/core/orchestrator.test.tsx`

## Prior art

_not recorded_

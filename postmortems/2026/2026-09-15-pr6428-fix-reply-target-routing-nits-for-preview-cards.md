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
source: enriched
---

# fix(channel): fix reply target routing, nits for preview cards, disallow same block in preview and split

[#6428](https://github.com/macro-inc/macro/pull/6428), merged 2026-09-15.

## Symptom

Reply targets could open another split within the same channel. A block could also be mounted in both its inline preview and a split.

## Root cause

`ReplyTarget` unconditionally used the cross-channel hint when opening its link, and layout creation did not check for a managed instance already mounted in a preview.

## Fix

`ReplyTarget.tsx` checks the current block and channel. `PreviewPanel.tsx` reuses matching instances, and `layoutManager.ts` checks mount state through the orchestrator before opening a duplicate. `DocumentPreview.tsx` also uses a blocking dropdown backdrop.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 11330
title: "fix(markdown): stop an unchanged document from counting as an edit"
date: 2026-11-18
area: "markdown"
crates:
  - "collaboration"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/fixture.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/loroSyncState.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.ts"
  - "packages/collaboration/src/collab/engine.test.ts"
  - "packages/collaboration/src/collab/engine.ts"
severity: user-facing
source: enriched
---

# fix(markdown): stop an unchanged document from counting as an edit

[#11330](https://github.com/macro-inc/macro/pull/11330), merged 2026-11-18.

## Symptom

Opening an API-created document could change its Updated time and create an edited activity without changing its content.

## Root cause

The editor wrote newly derived `searchText` and the markdown version stamp into otherwise unchanged stored state. The sync service interpreted that write as an edit.

## Fix

Track changed blocks in `CollabProvider.tsx` and compare them against the stored content before writing. Preserve stored derived fields on unchanged content so metadata-only differences don't look like a body edit.

## How it was found

The PR body records two dev opens writing only derived fields and a local reproduction using a dirty update without a content change.

## Prevention

`loroSyncState.test.ts` covers keeping stored state for unchanged blocks.

## Prior art

None found.

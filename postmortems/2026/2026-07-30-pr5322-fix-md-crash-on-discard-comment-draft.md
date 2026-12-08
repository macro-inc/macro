---
pr: 5322
title: "fix(md): fix md crash on discard comment draft"
date: 2026-07-30
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/misc/TableMoveHandle.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/shared/utils.ts"
severity: user-facing
source: enriched
---

# fix(md): fix md crash on discard comment draft

[#5322](https://github.com/macro-inc/macro/pull/5322), merged 2026-07-30.

## Symptom

Discarding a Markdown comment draft could crash the editor.

## Root cause

_not recorded_

## Fix

Change listener and plugin registration in `apps/web/src/lib/core/component/LexicalMarkdown/component/misc/TableMoveHandle.tsx` to use `lazyRegister` and `mergeRegister`. Update cleanup in the shared plugin utilities.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

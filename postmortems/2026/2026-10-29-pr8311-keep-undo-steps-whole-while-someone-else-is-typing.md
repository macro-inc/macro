---
pr: 8311
title: "fix(collab): keep undo steps whole while someone else is typing"
date: 2026-10-29
area: "collab"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/undo.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/regressions.browser.e2e.ts"
  - "packages/lexical-core/constants.ts"
severity: user-facing
source: enriched
---

# fix(collab): keep undo steps whole while someone else is typing

[#8311](https://github.com/macro-inc/macro/pull/8311), merged 2026-10-29.

## Symptom

When collaborators typed concurrently, undo could remove only the last few characters of a local typing burst.

## Root cause

Remote updates restored the caret with a selection-only update, which changed the merge state in `registerLoroHistory` and split the local undo group.

## Fix

Ignore remote collaboration and selection restoration tags in `collaboration/undo.ts` when computing local history groups. Subsequent local keystrokes can remain in the same undo group.

## How it was found

A collaboration fuzzer found the split undo, and a two-person browser scenario reproduced it.

## Prevention

Add the overlapping typing case to `apps/web/src/lib/core/component/LexicalMarkdown/fuzz/regressions.browser.e2e.ts`.

## Prior art

- [#8310](https://github.com/macro-inc/macro/pull/8310): added a separate tag for caret restoration after a remote edit.

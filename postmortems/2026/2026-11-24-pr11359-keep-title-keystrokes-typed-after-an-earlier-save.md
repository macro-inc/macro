---
pr: 11359
title: "fix(block-md): keep title keystrokes typed after an earlier save"
date: 2026-11-24
area: "block-md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/TitleEditor.test.tsx"
  - "apps/web/src/features/block-md/component/TitleEditor.tsx"
  - "apps/web/src/features/entity/queries/rename.test.tsx"
  - "apps/web/src/features/entity/queries/rename.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(block-md): keep title keystrokes typed after an earlier save

[#11359](https://github.com/macro-inc/macro/pull/11359), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Typing a document title quickly and pressing Enter could lose the last characters typed. The title briefly showed the whole text, then dropped back to an earlier part of it, and only that part was saved.

The title saves 400ms after the last keystroke, so when someone pauses partway through a title, that part saves. The title editor then copied the document's saved name back into the title whenever the document's preview republished. A one-shot flag guarded the copy, and the next republish cleared it, whatever that republish carried. The preview republishes on any change to its batch, not only to the name. On a new document, the preview's first response was requested when the document opened. It can land after the title is typed and Enter pressed (reproduced with GraphQL responses held for 1.5s), and the cache publishes it twice in quick succession. The first republish used up the flag. The second wrote the saved prefix over the title, and that change to the title cancelled the save still waiting for its debounce. The other guard skipped the copy while the title was focused and differed from the optimistic name. It never fired, because every keystroke sets the optimistic name to the title's own text, and Enter or a click away takes the focus.

The 400ms debounce was not the cause. A longer one would leave the text exposed for longer.

## Fix

```
                 typing   pause   typing  Enter
title            Weekly ─────────  design sync ──▶ body
save             "Weekly" ──────────────────────▶ settles
preview republish                       "" , "Weekly"
before:  title := "Weekly", pending save of "Weekly design sync" dropped
after:   ignored (a save is waiting/in flight); "Weekly design sync" saved
```

The saved name is compared by value, so a republish carrying the same name does nothing. A changed name goes into the title only when the title has no edits of its own. That means no save waiting for the debounce, none in flight, and nothing typed into an open emoji or tag menu. A rename made elsewhere still shows, once the title's own renames settle.

The title's renames share one TanStack mutation scope per document. Each is sent once the one before it settles, across every editor of the document, including one closed with a save still running:

```
editor A  "Weekly" ──▶ in flight ───────▶ settles
editor A  "Weekly sync" (sent on close) ─ waits ─▶ sent ─▶ settles
editor B  (reopened) "Weekly sync agenda" ─────── waits ──▶ sent
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/TitleEditor.test.tsx`
- `apps/web/src/features/entity/queries/rename.test.tsx`

## Prior art

_not recorded_

---
pr: 14438
title: "fix(md): read collaboration cursors without committing pending updates"
date: 2026-12-07
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/remote-cursor.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/misc/TableSelectionActionBar.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/large-undo.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test/large-undo.browser.e2e.ts"
severity: user-facing
source: written
---

# fix(md): read collaboration cursors without committing pending updates

[#14438](https://github.com/macro-inc/macro/pull/14438), merged 2026-12-07.

## Symptom

In a collaborative markdown document, focusing the editor while a `CAN_UNDO_COMMAND`/`CAN_REDO_COMMAND` listener was registered ran about 740 rounds of update listeners. It ended in `Maximum call stack size exceeded` (surface `collab-lexical-to-loro-sync`) and sent a burst of awareness updates to every peer. Content, undo and persistence were unaffected. On `main` nothing outside tests registers those listeners, so the loop was latent there; the unmerged database picker was the first to register them.

## Root cause

`localCursorUpdate` (`CollabProvider.tsx`) and `refreshRemoteCursors` (`remote-cursor.tsx`) called `editor.read()` from inside update listeners, and so did the touch-only table selection bar (`TableSelectionActionBar.tsx`). Lexical keeps an update's `onUpdate` callbacks until its listeners finish. While they are pending, the Loro history listener's `CAN_UNDO`/`CAN_REDO` dispatches leave a pending update. `read()` commits that pending update first, which runs every update listener again from inside the current round.

## Fix

The two collaboration functions read `editor.getEditorState()`, and the table selection bar reads the state its update listener receives, each passing the editor as context. That reads the committed state without flushing anything. The bar's `SELECTION_CHANGE_COMMAND` handler already runs inside an update, so it reads the selection directly.

## How it was found

The database picker registered the first `CAN_UNDO`/`CAN_REDO` listeners. Its Esc and Enter paths call `editor.focus()`, and integration testing of the picker found the overflow. Captured stacks showed `read` → `$commitPendingUpdates` → `triggerListeners` repeating.

## Prevention

A large-undo browser test focuses the collaborative editor, with the table selection bar mounted, and both listeners registered. It expects one focus callback, at most two awareness updates and no overflow; before the fix it saw 743 callbacks, and with only the bar's old read it saw 2 and an overflow. No CI job runs that suite, so it is a manual regression check, listed in the documents agent guide. The guide also states the rule: inside an update listener, read `editor.getEditorState()`, not `editor.read()`.

## Prior art

None found (postmortems, git log and merged fix PRs searched for `CollabProvider`, `localCursorUpdate`, `editor.read`, `Maximum call stack`, re-entrant updates, awareness).

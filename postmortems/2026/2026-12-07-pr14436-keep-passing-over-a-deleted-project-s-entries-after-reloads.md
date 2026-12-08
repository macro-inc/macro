---
pr: 14436
title: "fix(projects): keep passing over a deleted project's entries after reloads"
date: 2026-12-07
area: "projects"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/lib/split-router/README.md"
  - "apps/web/src/lib/split-router/history/browser.ts"
  - "apps/web/src/lib/split-router/history/shared.ts"
  - "apps/web/src/lib/split-router/history/solid-router.ts"
  - "apps/web/src/lib/split-router/history/types.ts"
  - "apps/web/src/lib/split-router/router/url.ts"
  - "apps/web/src/lib/split-router/tests/history.test.ts"
  - "apps/web/src/lib/split-router/tests/router.test.ts"
  - "docs/agent-guide/tasks.md"
  - "postmortems/2026/2026-12-07-pr14436-keep-passing-over-a-deleted-project-s-entries-after-reloads.md"
severity: user-facing
source: written
---

# fix(projects): keep passing over a deleted project's entries after reloads

[#14436](https://github.com/macro-inc/macro/pull/14436), not yet merged.

## Symptom

Open a project's Overview, then its Tasks tab, reload, delete the project from
its title menu, and reload again. The browser's Back then opened the Overview
as "Project unavailable". Without the second reload, Back passed over it.

## Root cause

After a reload, a pane holds only the entry it reloaded on. The deletion
forgot the ids of the entries it removed from panes, kept per tab in
`sessionStorage`. The Overview's browser entry from before the first reload
belonged to no pane, though, and only the in-memory rule from
`passOverShowing` covered it. The second reload dropped that rule. The same
gap let a reload reach an entry the pane's own Back had left behind.

## Fix

The path-mode history adapters (browser, and Solid Router outside hash mode)
now record the newest 100 locations the tab has shown, also in
`sessionStorage`: what they read at start, write, and land on. A replace
drops what the overwritten entry showed, so stepping through items in place
doesn't push older entries out. When a removal registers its rule, it decodes
those locations and forgets the ids, held by no pane, of the ones that show
what it removed, in the same persisted set and released with the removal.
Those entries stay passed over after any later reload. Hash mode keeps no
record, so it stays as before. Records use both the browser history index and
pane entry ids, preserving other browser entries that show the same pane
entry and entries from before a fresh document resets the index. Each
removal holds forgotten ids independently: releasing one cannot release
another removal's hold or an id persisted before the current document.
Replacements without pane state also remove the overwritten record, and
the browser's first-entry fallback records the location it installs.

## How it was found

Found on dev while verifying #13781: the five steps above, run on a throwaway
project. An independent review of the fix found that replace navigations
(stepping through mail with j/k) filled the record and pushed older entries
out, and that no test covered skipping entries a pane still holds.

## Prevention

Router tests run the reload, delete, reload and Back sequence through the
browser and Solid Router adapters, also after 101 in-place steps, with the
removal released, and with another pane holding a matching entry. Each fails
without its change. Unit tests cover the record across a reload, a replace,
its cap, unreadable storage, and where Back and Forward land. The hash-mode
test asserts that the adapter exposes no record. Regression tests also cover
duplicate pane entries in browser history, restarted history indexes,
overlapping removal releases, ids forgotten before a reload, replacements
without pane state, and the first-entry fallback.

## Prior art

- #13781: made removals forget entry ids per tab and pass over entries no pane
  holds, but only for the session; this makes the latter survive reloads.
- #13759: removes a deleted project's entries from every pane's history; the
  record must cover every location shape those removals match.
- #322: pruned deleted items from split histories only; each fix in this line
  added a removal path to one more store.
- #13824: releases a removal's forgotten ids on Undo; ids forgotten from the
  record go through the same release.
- #4371: entry ids in history state are what the record and the forgotten set
  match on.

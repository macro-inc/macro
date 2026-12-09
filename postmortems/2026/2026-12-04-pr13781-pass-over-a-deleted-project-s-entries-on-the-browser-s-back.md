---
pr: 13781
title: "fix(projects): pass over a deleted project's entries on the browser's Back and Forward"
date: 2026-12-04
area: "projects"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/lib/split-router/README.md"
  - "apps/web/src/lib/split-router/history/browser.ts"
  - "apps/web/src/lib/split-router/history/memory.ts"
  - "apps/web/src/lib/split-router/history/shared.ts"
  - "apps/web/src/lib/split-router/history/solid-router.ts"
  - "apps/web/src/lib/split-router/history/types.ts"
  - "apps/web/src/lib/split-router/router/pane-navigation.ts"
  - "apps/web/src/lib/split-router/router/url-navigation.ts"
  - "apps/web/src/lib/split-router/router/url.ts"
  - "apps/web/src/lib/split-router/tests/fake-solid-router.ts"
  - "apps/web/src/lib/split-router/tests/history.test.ts"
  - "apps/web/src/lib/split-router/tests/router.test.ts"
  - "docs/agent-guide/tasks.md"
  - "postmortems/2026/2026-12-04-pr13781-pass-over-a-deleted-project-s-entries-on-the-browser-s-back.md"
severity: user-facing
source: written
---

# fix(projects): pass over a deleted project's entries on the browser's Back and Forward

[#13781](https://github.com/macro-inc/macro/pull/13781), not yet merged.

## Symptom

After deleting a project from its title menu, the browser's Back (and Forward
after it) could still open the project as "Project unavailable", although the
app's own Back no longer reached it.

## Root cause

Deleting a project removes its entries from every pane's history, but browser
history entries keep their own copy of each pane's entry id and location. On
Back or Forward the router decoded the landed entry, found no pane holding
that id, and created a fresh entry for the deleted project. Nothing told the
history adapters which entries had been removed.

## Fix

Removals now tell the history adapter which entry ids they dropped, kept per
tab in `sessionStorage`. The browser, Solid Router and memory adapters pass
over a landed entry that shows one, in the same direction the pane's own Back
goes. For the session, a removal's rule also catches entries that no pane
holds any more. If Back finds nothing before a removed first entry, that
entry shows where Back started from. The Solid Router adapter does this only
in path mode: under `HashRouter` (the desktop and mobile apps) Back and
Forward behave as before, since those apps' Back and Forward controls go
through the panes' own histories, which already pass over removed entries; a
webview's own Back there, such as a mouse back button it handles, still
reaches them. The split layout passes one predicate per removal across
splits, so email triage doesn't push a deleted project's rule out of the cap.

## How it was found

Reproduced on dev from the task report with a throwaway project: Overview, then
Tasks, delete from the title menu, then browser Back opened the project as
unavailable. An independent review of the fix found the stranded first entry,
rules that were never registered or got pushed out, and a check that read a
lagging location, all before merge. A review of a hash-mode pass-over found
that it changed every Back and Forward in the native apps, so hash mode was
left as it was.

## Prevention

Split router tests cover the browser, Solid Router and memory adapters
passing over forgotten entries on Back and Forward, after a reload, past the
first entry, at a first entry with nothing before it, and through the whole
router, including entries no pane holds. Each fails without its change. Hash
mode's Back, Forward and Forward held by a guard are tested to behave as on
main. The layout's one predicate per removal isn't unit tested: the
rule count only shows after hundreds of removals through a mocked layout. The
README's "Removed entries" section states the contract.

## Prior art

- #13759: leaves a deleted project's page and removes its entries from every
  pane's history; this makes the browser's Back and Forward honour that
  removal too.
- #322: filters deleted items out of split histories on delete; the removal
  now reaches browser history as well.
- #4371: keeps history items reactive so entry state survives; entry ids in
  browser state are what this change matches on.

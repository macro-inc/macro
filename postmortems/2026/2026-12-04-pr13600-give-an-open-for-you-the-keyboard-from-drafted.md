---
pr: 13600
title: "fix(suggestions): give an open For you the keyboard from Drafted by Macro"
date: 2026-12-04
area: "suggestions"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/focus-browser-test/fixture.tsx"
  - "apps/web/src/components/app/split-layout/focus-browser-test/split-focus.browser.e2e.ts"
  - "apps/web/src/components/app/split-layout/focus-browser-test/stand-ins/split-panel.tsx"
  - "apps/web/src/components/app/split-layout/focus-browser-test/vite.config.ts"
  - "apps/web/src/features/suggestions/AGENTS.md"
  - "apps/web/src/features/suggestions/draft-origin.tsx"
  - "apps/web/src/features/suggestions/suggestion-actions.test.ts"
  - "apps/web/src/features/suggestions/suggestion-actions.ts"
  - "docs/agent-guide/home.md"
severity: user-facing
source: written
---

# fix(suggestions): give an open For you the keyboard from Drafted by Macro

[#13600](https://github.com/macro-inc/macro/pull/13600), opened 2026-12-04.

## Symptom

With For you already open in another split, pressing a reply draft's
**Drafted by Macro** footer scrolled For you to the suggestion but left the
keyboard on the footer in the thread. When another column fitted, For you was
not even made the active split.

## Root cause

`openSuggestion` always asked for a new split (`preferNewSplit: true`). When no
column fits, the router falls back to the thread's pane, its claim yields to
For you and activates it, but nothing then hands it the keyboard. When a
column fits, the app pane policy sends the open into the For you split, which
commits the new search in place without being activated or focused.

## Fix

`openSuggestion` follows search results' rule: it asks `paneShowing` whether
a split other than the one the open starts in shows For you. If one does, and
not on touch, it opens from the thread's split without `preferNewSplit`, so the
claim always yields to For you, which carries the suggestion and comes up, and
passes `focusShownPane` so that split takes the keyboard.

## How it was found

The dev end-to-end check of the footer, run after #13433 shipped it.

## Prevention

The split focus browser test drives the real footer bar and opener into an open
For you split by click, Enter and Shift-click, at the fixture's 1200px and at
1800px, where another column fits. Each press opens a new suggestion, and the
test checks For you received it. With `focusShownPane` alone, the 1800px run
fails.

## Prior art

- [#13106](https://github.com/macro-inc/macro/pull/13106) postmortems/2026/2026-12-02-pr13106-reuse-a-result-s-open-split-on-shift-click-and.md: an open that may land in a split already showing the target resolves that split with `paneShowing` and opens from the source pane so the claim yields; this fix follows it.
- [#13058](https://github.com/macro-inc/macro/pull/13058) postmortems/2026/2026-12-02-pr13058-focus-the-split-a-shift-click-reuses.md: reuse branches activated an existing view without returning focus; `bringForward` covers entity views, not router-claimed components like For you.
- [#13433](https://github.com/macro-inc/macro/pull/13433) postmortems/2026/2026-12-03-pr13433-draft-only-in-owned-inboxes-link-drafts-to-for-you.md: added the footer and `openSuggestion`, which only ever asked for a new split.
- Pattern: opens that reuse a split by claim bring it up or update it without the keyboard, unless the caller yields to the shown pane with `focusShownPane`.

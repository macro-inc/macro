---
pr: 13959
title: "ci(pptx): run the presentation editor browser suite in Main Tests"
date: 2026-12-05
area: "pptx"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "apps/web/src/features/block-pptx/components/comments-pane.tsx"
  - "apps/web/src/features/block-pptx/browser-test/pptx-pictures.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/browser-test/pptx-review.browser.e2e.ts"
severity: user-facing
source: written
---

# ci(pptx): run the presentation editor browser suite in Main Tests

[#13959](https://github.com/macro-inc/macro/pull/13959), merged 2026-12-05.

## Symptom

In the presentation editor, Escape pressed on a ribbon menu that had just
opened (focus still on its button) closed the menu and also deselected the
picture or shape. After right-click ▸ New Comment on a slide, the comment
composer opened without focus, so typing went nowhere. A ribbon menu opened
right after picking a text effect (or any other text format) closed again on
its own.

## Root cause

The editor's document-level keydown handler skipped keys only when focus was
inside a `[role="menu"]` or `[role="dialog"]`. Before Kobalte moves focus into
a popover, focus is on its trigger, so Escape reached `onStageKeyDown` and
cleared the selection. The slide's context menu always refocused the stage on
close (`onOpenChange` → `refocus`, then Kobalte's own close autofocus), which
took focus back from the composer the menu item had just opened; while the
modal menu was still open, its focus trap had already blocked the composer's
own autofocus. Text formatting commands refocus the slide once their change
has applied (`formatWith(...).then(refocus)`); a menu opened in that window
lost focus to the slide, and Kobalte closed it. A ribbon menu that closes
also refocuses the slide in a microtask when focus is on the page, which hit a
menu reopened in the same tick the same way.

## Fix

The document handler leaves Escape to any open ribbon menu
(`[aria-haspopup][aria-expanded="true"]` in the editor). A context-menu item
that opens somewhere to type sets `focusAfterMenu`; the stage refocus skips
it, and the menu's `onCloseAutoFocus` (after Kobalte's restore) focuses the
composer instead. A command marks which ribbon menu is open when it starts
(`refocusLater`) and refocuses when done only if no other menu has opened
since, so the menu it came from still closes; a ribbon menu's own close-time
refocus skips while another menu is open.

## How it was found

The presentation browser suite's first Main Tests runs failed in Picture
Format and Review tests; the traces showed the picture deselected after Escape
and an empty composer after typing. Both reproduce locally on every run once
the test does what a user does (Escape with focus on the menu button; typing
into the focused composer instead of Playwright `fill`). The late refocus
showed up in the full suite on `main` with `--repeat-each=3` (Text Effects
failed one run in three, the Glow item detaching mid-hover).

## Prevention

`pptx-pictures`: "Escape closes a Picture Format menu and keeps the picture
selected". `pptx-review`: after right-click ▸ New Comment the composer must be
focused, and the comment is typed with the keyboard. `pptx-pictures`: "a menu
opened while a text effect applies stays open" picks a shadow and reopens the
menu in the same tick; it failed every run before the fix.

## Prior art

- #13783: a document-level Escape handler ran before the open layer; act only
  on Escape the layer did not claim.
- #13696: a Kobalte layer takes Escape while it is the top layer; the host
  defers to it.
- #13735, #13283: take over close focus in `onCloseAutoFocus`, after Kobalte's
  own restore.
- #11080: a context menu's late close step landed on the surface its item had
  just opened.
- #10028, #2841: a late programmatic focus raced Kobalte's own focus handling;
  guard a timed refocus when another layer is open.

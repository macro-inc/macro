---
pr: 13716
title: "fix(pdf): give the focus back when the PDF's find bar closes"
date: 2026-12-04
area: "pdf"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/block-pdf/browser-test/find-focus.browser.e2e.ts"
  - "apps/web/src/features/block-pdf/browser-test/fixture.tsx"
  - "apps/web/src/features/block-pdf/browser-test/index.html"
  - "apps/web/src/features/block-pdf/browser-test/playwright.config.ts"
  - "apps/web/src/features/block-pdf/browser-test/vite.config.ts"
  - "apps/web/src/features/block-pdf/component/SimpleSearch.tsx"
  - "apps/web/src/lib/core/component/createFindBarController.ts"
  - "docs/agent-guide/files.md"
severity: user-facing
source: written
---

# fix(pdf): give the focus back when the PDF's find bar closes

[#13716](https://github.com/macro-inc/macro/pull/13716).

## Symptom

In a PDF, after clicking a page, pressing Cmd+F, finding a word and closing
the find bar (Escape, its close button or Cmd+F again), the keyboard focus was
on the page body: Cmd+F no longer reopened the bar until the PDF was clicked
again, and after the close button Page Down did not move the PDF either. The
PDF itself stayed where it was.

## Root cause

The find bar unmounts with the focus in its field. The channel find bar gives
it back through `createFindBarController`, but the PDF viewer's find
(`SimpleSearch.tsx`) builds its own controller, sharing only the bar's look and
the controller's types, and its close only closed the search and hid the bar.

## Fix

The focus return moves out of `createFindBarController` into
`createFindBarFocus` in the same module: it keeps what had the focus as the bar
opens (or where the person last came back into the field from) and gives it
back without scrolling as the bar closes, falling back when that element is
gone. The channel controller uses it unchanged, and `SimpleSearch` now uses it
too, with the viewer's scroller as its fallback.

## How it was found

The dev check of the channel find bar fix, run over PDF find as well.

## Prevention

A backend-free browser test of the PDF's find bar
(`block-pdf/browser-test/find-focus.browser.e2e.ts`) scrolls the page out of
view as a found word does, then checks Escape, the close button and Cmd+F each
give the page back without moving the PDF, that Page Down scrolls after, and
that the viewer takes the focus when the page is gone. It fails on the previous
code, where the focus lands on the body, and on a return that scrolls the page
back into view.

## Prior art

- [#13659](https://github.com/macro-inc/macro/pull/13659): gave the channel find bar's focus back in `createFindBarController`; the PDF's own controller was left out.
- [#13082](https://github.com/macro-inc/macro/pull/13082), [#12728](https://github.com/macro-inc/macro/pull/12728): focus restored to an element that was gone fell to the body; each needed a surviving fallback, here the viewer's scroller.
- [#221](https://github.com/macro-inc/macro/pull/221): the element to restore was read after the open state changed; here it is read before the bar opens.
- [#13130](https://github.com/macro-inc/macro/pull/13130): a control that took the focus and then unmounted dropped it to the body; the close button here takes the focus before closing, which the return ignores.

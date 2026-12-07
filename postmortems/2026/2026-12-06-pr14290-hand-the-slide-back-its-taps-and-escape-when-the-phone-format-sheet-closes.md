---
pr: 14290
title: "fix(pptx): hand the slide back its taps and Escape when the phone Format sheet closes"
date: 2026-12-06
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/views/mobile/pane-sheet.tsx"
  - "apps/web/src/features/block-pptx/views/mobile/editor-layout.tsx"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
severity: user-facing
source: written
---

# fix(pptx): hand the slide back its taps and Escape when the phone Format sheet closes

[#14290](https://github.com/macro-inc/macro/pull/14290).

## Symptom

On a phone, after selecting a text shape, opening Format and closing the sheet
with Escape, a single tap on the still selected shape did not start editing
until the finger paused for most of a second. An Escape pressed before focus
reached the sheet sometimes deselected the shape instead of closing the sheet.

## Root cause

- The pane sheet asked the drawer to restore focus, so closing it put focus
  back on the Format button instead of the slide, after the pane's own close
  had focused the slide.
- The slide counted two taps on the same shape within the double tap window
  as a double tap even when a tap on the Format button and the sheet came in
  between, so a quick tap after closing the sheet was left to the double
  click.
- The editor's document key handler lets an early Escape through only for a
  button marked `aria-haspopup` with `aria-expanded="true"` (the ribbon
  menus' guard from #13959). The phone Format button had neither, so an Escape
  before the sheet took focus reached the stage, which deselected.

## Fix

- The pane sheet no longer restores focus to its opener; the pane's close
  hands focus to the slide.
- A press anywhere off the slide forgets the last shape tap, so the next tap
  on the shape is a tap of its own.
- The phone Format button carries `aria-haspopup="dialog"` and an
  `aria-expanded` that follows the pane (`formatPaneOpen` on the ribbon env).

## How it was found

Phone tests for single tap editing (#14082) after #14086.

## Prevention

`pptx-phone.browser.e2e.ts` closes the Format sheet with Escape and checks the
slide has focus and that one tap edits the title, and presses Escape on the
Format button before the sheet takes focus and checks the selection stays.
Both failed before the fix.

## Prior art

- [#13959](https://github.com/macro-inc/macro/pull/13959)
  (`postmortems/2026/2026-12-05-pr13959-presentation-menus-keep-escape-and-focus.md`):
  the Escape guard keys off `aria-haspopup`/`aria-expanded`; a new popup
  surface has to set them.
- [#13735](https://github.com/macro-inc/macro/pull/13735)
  (`postmortems/2026/2026-12-04-pr13735-return-focus-after-the-stage-confirmations-and-label-reset-s-confirm-reset.md`):
  a phone drawer's focus restore goes to the opener; the owner should send
  focus where it belongs.
- [#14090](https://github.com/macro-inc/macro/pull/14090)
  (`postmortems/2026/2026-12-05-pr14090-let-the-keyboard-move-through-the-editor-and-out-of-the-stage.md`):
  the editor's own focus return after dialogs.

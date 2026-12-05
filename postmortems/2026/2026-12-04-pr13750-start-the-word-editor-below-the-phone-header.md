---
pr: 13750
title: "fix(write): start the Word editor below the phone header"
date: 2026-12-04
area: "write"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/block-write/DocxBlock.tsx"
  - "docs/agent-guide/documents.md"
  - "postmortems/2026/2026-12-04-pr13750-start-the-word-editor-below-the-phone-header.md"
severity: user-facing
source: written
---

# fix(write): start the Word editor below the phone header

[#13750](https://github.com/macro-inc/macro/pull/13750).

## Symptom

On a phone, a `.docx` opened in the Word editor drew its formatting toolbar
(Undo, Bold and the rest) under the floating header with the file's name, so
the first buttons were covered. An open error and the opening line sat under
the header too. A `.docx` that isn't a Word file showed its PDF preview below
the header, but with a blank band of the header's height above its first
page.

## Root cause

On touch the split's header floats over the pane, and each view starts its
content below it with `--mobile-content-inset-top`. The Word block applied
that inset only to the PDF preview it shows for a `.docx` that isn't a Word
file, added in #13645; the editor and its other states started at the top of
the pane. The PDF viewer also pads its pages by the same inset on a phone,
because a standalone PDF scrolls under the header, so inside the Word block
the preview cleared the header twice.

## Fix

The Word block's pane carries the inset on touch, as the markdown editor's
does, so the toolbar, the error, the opening line and the PDF preview all
start below the floating header. The PDF preview's wrapper sets the inset to
zero for the viewer inside it, as the CRM record view does for its content.

## How it was found

A dev check of the Word editor on a phone measured the toolbar at the top of
the pane, under the header's 51 px. A review of the first version pointed at
the PDF viewer's own padding, and the dev build on a phone showed the extra
band.

## Prevention

The inset now lives on the block's outer pane, so a new state in the Word
block starts below the header without its own padding. A block that hosts
another view's viewer zeroes the inset for it, since that viewer pads for a
header it no longer sits under.

## Prior art

- [#13645](https://github.com/macro-inc/macro/pull/13645) postmortems/2026/2026-12-04-pr13645-show-the-pdf-preview-of-a-docx-that-isn-t-a-word-file.md: put the PDF preview under the phone header inside the Word block, the only state that cleared it.

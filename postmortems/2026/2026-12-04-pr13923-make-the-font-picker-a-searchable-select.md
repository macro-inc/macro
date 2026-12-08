---
pr: 13923
title: "fix(pptx): make the font picker a searchable select"
date: 2026-12-04
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/browser-test/pptx-font-picker.browser.e2e.ts"
  - "apps/web/src/features/block-pptx/components/ribbon/font-controls.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/font-picker.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/home-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/ribbon.tsx"
  - "apps/web/src/features/block-pptx/core/font-source.test.ts"
  - "apps/web/src/features/block-pptx/core/font-source.ts"
  - "apps/web/src/features/block-pptx/core/formatting.ts"
  - "apps/web/src/features/block-pptx/primitives/create-common-font-source.ts"
  - "apps/web/src/features/block-pptx/views/pptx-editor.tsx"
  - "postmortems/2026/2026-12-04-pr13923-make-the-font-picker-a-searchable-select.md"
severity: user-facing
source: written
---

# fix(pptx): make the font picker a searchable select

[#13923](https://github.com/macro-inc/macro/pull/13923), merged 2026-12-04.

## Symptom

The presentation editor's font family box accepted any typed name and applied it as the font. When open, it looked like a plain text box rather than a search.

## Root cause

The ribbon's `Combo` was a free-text `<input>` whose Enter and blur committed whatever had been typed (`onCommit(text)`). The list was only a suggestion under it, so nothing restricted the value to listed fonts.

## Fix

The family picker is a Kobalte `Combobox` select. It has a trigger showing the font, a "Search fonts" field, and sections fed by a `PptxFontSource`. Only listed fonts can be picked. Closing without a pick returns focus to the text or slide, and Tab is claimed in the search field. The size box keeps typed sizes but is framed as a select, and its arrow steps keep focus.

## How it was found

Reported while testing on dev: "you shouldn't be able to type custom into this box … right now it looks like a text box."

## Prevention

`pptx-font-picker.browser.e2e.ts` checks that an unlisted name commits nothing, that closing never leaves focus on the page, that Tab doesn't move the selection, and that the size arrows step repeatedly. `core/font-source.test.ts` covers the sections and the selected key.

## Prior art

- [#9288](https://github.com/macro-inc/macro/pull/9288): in a combobox, Enter on typed text that matches no option must not commit something. Decide deliberately what an unmatched query does.

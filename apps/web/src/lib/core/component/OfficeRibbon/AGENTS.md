# OfficeRibbon

## What it is

The ribbon shared by the office editors (presentations, spreadsheets, Word
files), modelled on PowerPoint's classic ribbon, and its phone form.

## Scope

- Owns: the tab strip and command row (`ribbon.tsx`), the controls placed in
  tabs (`controls.tsx`), its heights (`metrics.ts`), the phone bar and command
  sheet (`phone.tsx`), the loading skeleton and Show tabs only storage.
- Not here: each editor's tabs and commands → `features/block-pptx/components/ribbon/`,
  `features/block-spreadsheet/components/SpreadsheetRibbon.tsx`,
  `features/block-write/components/DocxRibbon.tsx`.

## Gotchas

- Groups step down rightmost first (small → icons → folded) through
  `createLabelCollapse`; a control must render at every `RibbonLevel` and in
  a phone sheet (`RibbonSheetContext`), so build tabs from these controls.
- A control with a caption shows no tooltip (`captionTooltip`); icon-only
  controls and fields keep theirs.
- Tab content is a function and is created inside providers: pass
  `OfficeCommandSheet`'s `provide` a wrapper that calls `content()` itself.
- The ribbon's height feeds the editors' skeletons and PowerPoint's layout;
  change `metrics.ts`, never a literal.
- Storage keys (`pptx-recent-colors`, `*-ribbon-tabs-only-v1`) hold people's
  settings: renaming one drops them.

## Checks

- Each editor's browser suite drives the ribbon:
  `features/block-{pptx,spreadsheet,write}/browser-test/`.

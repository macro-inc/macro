# OfficeRibbon

## What it is

Shared office ribbon (tab strip, command row, collapse rules) and phone
command bar/sheet used across office editors.

## Scope

- Owns: the tab strip and command row (`ribbon.tsx`), layout contexts
  (`context.tsx`), buttons/groups (`controls.tsx`), floating menus
  (`popover.tsx`), numeric/color-bar fields (`fields.tsx`), fixed heights
  (`metrics.ts`), phone bar/sheet (`phone.tsx`), loading skeleton
  (`skeleton.tsx`), and generic Show-tabs-only storage (`tabs-only.ts`).
- Not here: editor-specific tabs, commands, storage keys, palettes, or
  KeyTips — keep those in each editor's feature directory.

## Gotchas

- Groups step down rightmost first (small -> icons -> folded) via
  `createLabelCollapse`; build tabs from these controls so every level and
  `RibbonSheet` work automatically.
- Controls with a visible caption omit tooltips (`captionTooltip`); icon-only
  controls, disabled controls, and `field` triggers keep theirs (touch sheets
  never show tooltips).
- Tab `content` is a thunk evaluated inside providers: pass
  `OfficeCommandSheet`'s `provide` a wrapper that invokes `content()`.
- `metrics.ts` drives editor skeletons and layouts; update it rather than
  hardcoding heights.
- Each editor owns its own `createRibbonTabsOnlyStore(storageKey)`; renaming
  a persisted key drops user preferences.
- Keep device switches (`isTouchDevice()`/`isMobile()`) in each block entry
  (FE-70), never inside `OfficeRibbon` or `OfficeRibbonSkeleton`.

## Checks

- Office editor browser suites under `apps/web/tests/engines/` drive this
  module.

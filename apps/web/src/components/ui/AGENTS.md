# Shared UI

## Gotchas

- `components/Pager/PagerSwipeGestures.tsx` owns shared swipe admission: it
  rejects nested horizontal scrollports, editable controls, modal surfaces, and
  `[data-pager-swipe-ignore]`. Consumer `canStart` adds only feature gating.
- `utils/create-sticky-displacement.ts` detects native sticky displacement from
  explicit scroller, natural-position marker, and resize-target accessors.
  Consumers pass refs; never find layout owners by feature selectors or infer
  sticking from a strip threshold.
- Keep Button sizes generic: sheet action and row geometry belongs to
  `SheetFooter` / `SheetRow`, calendar field geometry to `ComposerFieldRow`.
- Give `ConfirmDialog` slot spacing or a borderless footer through
  `bodyClass` / `footerClass`; never target shared dialog descendants with
  feature selectors.

## Related

- Focus rings and Button states: [UI components](../../../.agents/ui-components/primitives.md)

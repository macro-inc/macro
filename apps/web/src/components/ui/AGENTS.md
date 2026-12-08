# Shared UI

- `components/Pager/PagerSwipeGestures.tsx` owns shared swipe admission: reject nested horizontal scrollports, editable controls, modal surfaces, and `[data-pager-swipe-ignore]`. Consumer `canStart` adds only feature-specific gating.
- `utils/create-sticky-displacement.ts` detects native sticky displacement from explicit scroller, natural-position marker, and resize-target accessors. Consumers pass refs; never discover layout owners by feature selectors or infer sticking from a strip threshold.
- Keep Button and Tabs focus indicators keyboard-only via focus-visible, including visible forced-colors outlines. Do not add PR-only pointer or touch focus overrides.
- Keep Button sizes generic; sheet action/row geometry belongs to SheetFooter/SheetRow, and calendar field/select geometry to ComposerFieldRow.
- Pass ConfirmDialog bodyClass/footerClass for opt-in slot spacing and borderless footers; never target shared dialog descendants with feature-specific selectors.
- Run the existing `bun run test src/components/ui` suites from `apps/web` after changes to these owners; extend existing tests rather than adding test files.

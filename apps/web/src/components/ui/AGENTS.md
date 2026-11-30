# Shared UI

- `components/Pager/PagerSwipeGestures.tsx` owns shared swipe admission: reject nested horizontal scrollports, editable controls, modal surfaces, and `[data-pager-swipe-ignore]`. Consumer `canStart` adds only feature-specific gating.
- `utils/create-sticky-displacement.ts` detects native sticky displacement from explicit scroller, natural-position marker, and resize-target accessors. Consumers pass refs; never discover layout owners by feature selectors or infer sticking from a strip threshold.
- Keep Button and Tabs focus indicators keyboard-only via focus-visible, including visible forced-colors outlines. Do not add PR-only pointer or touch focus overrides.
- Run `bun run test src/components/ui/components/Pager src/components/ui/utils/create-sticky-displacement.test.ts` from `apps/web` after changes to these owners.

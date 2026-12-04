---
pr: 9185
title: "fix(split-layout): show no close button on a lone split"
date: 2026-11-02
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/layoutUtils.ts"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en/split-menu.ts"
  - "apps/web/src/lib/i18n/locales/es.ts"
  - "apps/web/src/lib/i18n/locales/fi.ts"
  - "apps/web/src/lib/i18n/locales/fr.ts"
  - "apps/web/src/lib/i18n/locales/hi.ts"
  - "apps/web/src/lib/i18n/locales/id.ts"
  - "apps/web/src/lib/i18n/locales/it.ts"
  - "apps/web/src/lib/i18n/locales/ja.ts"
  - "apps/web/src/lib/i18n/locales/ko.ts"
  - "apps/web/src/lib/i18n/locales/nb.ts"
  - "apps/web/src/lib/i18n/locales/nl.ts"
  - "apps/web/src/lib/i18n/locales/pl.ts"
  - "apps/web/src/lib/i18n/locales/pt-PT.ts"
  - "apps/web/src/lib/i18n/locales/ru.ts"
  - "apps/web/src/lib/i18n/locales/sv.ts"
  - "apps/web/src/lib/i18n/locales/th.ts"
  - "apps/web/src/lib/i18n/locales/translated-from.json"
  - "apps/web/src/lib/i18n/locales/vi.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hans.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hant.ts"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(split-layout): show no close button on a lone split

[#9185](https://github.com/macro-inc/macro/pull/9185), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

On desktop, a detail view that is the only split open (for example an agent session opened from Home) still drew a full-size X in its header, labelled Return to list. With one split there is nothing to close, so it should have no X at all. Several splits already use the small frame-corner close button.

## Fix

- `SplitHeader.tsx`: remove `SplitCloseButton`. On desktop it only rendered for a lone, non-list split. On touch it sat in the non-touch fallback, so it never rendered there.
- `SplitPanel.tsx`: the frame-corner close still shows only when several splits are visible; its label now uses the existing `splitMenu.closeSplit` translation instead of a literal string.
- `layoutUtils.ts` and locales: remove the now-unused `closeSplitOrReturnToList` helper and `splitMenu.returnToList` message. `Cmd+Esc` / `Opt+Esc` still returns a lone detail split to its list.
- `SplitPanel-frame-close.test.tsx`: a lone desktop detail split shows no close button; with several splits, the corner button closes the split.
- Update `docs/agent-guide/navigation.md` and `docs/agent-guide/ui-conventions.md`.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_01QNf2TRSGz9YAPSeu9tPnvS

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx`

## Prior art

_not recorded_

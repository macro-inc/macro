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
source: enriched
---

# fix(split-layout): show no close button on a lone split

[#9185](https://github.com/macro-inc/macro/pull/9185), merged 2026-11-02.

## Symptom

A lone desktop detail split showed a full-size close icon labeled Return to list.

## Root cause

 `SplitHeader` rendered a dedicated close button for a lone non-list split, separate
from the frame-corner close control for multiple splits.

## Fix

`apps/web/src/components/app/split-layout/components/SplitHeader.tsx` removes the
lone-split button. `SplitPanel.tsx` keeps the translated frame-corner action for
multiple splits, and the keyboard escape action still returns to the list.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx`
verifies visibility in lone and multiple splits and closing via the corner control.

## Prior art

None found.

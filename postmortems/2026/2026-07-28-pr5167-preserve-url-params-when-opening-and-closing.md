---
pr: 5167
title: "fix(settings): preserve url params when opening and closing settings"
date: 2026-07-28
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/previewPersistence.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutUrlSync.test.ts"
  - "apps/web/src/components/app/split-layout/tests/previewPersistence.test.ts"
  - "apps/web/src/lib/core/constant/SettingsState.tsx"
  - "apps/web/src/lib/core/constant/settingsSplitUrl.test.ts"
  - "apps/web/src/lib/core/constant/settingsSplitUrl.ts"
severity: user-facing
source: backfilled
---

# fix(settings): preserve url params when opening and closing settings

[#5167](https://github.com/macro-inc/macro/pull/5167), merged 2026-07-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening settings on desktop collapses the layout to a solo settings split and remembers only `location.pathname` as the "Back to app" target. Controller/Viewer Preview Pairs live in the `preview` query param, so closing settings restored the splits but severed their Controller/View links (any other query/hash state was dropped too). Moving settings from fullscreen into a docked split lost the params the same way.

**Fix**

- The settings return-to snapshot now captures the full base-relative URL — path, query, and hash — and closing settings navigates back to it, so the URL→layout sync re-links the Preview Pairs.
- New `settingsSplitUrl.ts` helpers own the URL surgery: `stripSettingsSplitFromUrl` removes the settings pair from a captured URL and remaps `preview` indices, since removing a URL pair shifts the pair indices after it (a pair referencing the settings split itself is dropped); `appendSettingsSplitToUrl` appends `settings/<tab>` at the end — which keeps existing indices valid — while carrying the query/hash along for move-to-split.
- `previewPersistence.ts` gains `remapPreviewQueryForRemovedSplit`, keeping the index-shift semantics next to the existing parse/serialize logic. Both helpers are unit-tested.

Session: https://claude.ai/code/session_01KKM2NiGdsVZYgH3Z7hDFAp

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/layoutUrlSync.test.ts`
- `apps/web/src/components/app/split-layout/tests/previewPersistence.test.ts`
- `apps/web/src/lib/core/constant/settingsSplitUrl.test.ts`

## Prior art

_not recorded_

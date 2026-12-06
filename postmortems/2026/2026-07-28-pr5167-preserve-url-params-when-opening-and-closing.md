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
source: enriched
---

# fix(settings): preserve url params when opening and closing settings

[#5167](https://github.com/macro-inc/macro/pull/5167), merged 2026-07-28.

## Symptom

Closing fullscreen settings or moving it into a split dropped query and hash state. Preview pairs lost their controller and viewer links.

## Root cause

The desktop settings return snapshot saved only `location.pathname`, although preview associations are encoded in the `preview` query parameter.

## Fix

`settingsSplitUrl.ts` preserves the full base-relative URL and handles adding or stripping a settings split. `previewPersistence.ts` removes preview pairs referencing the deleted split and shifts later indices.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/constant/settingsSplitUrl.test.ts` covers appending and stripping settings splits. `apps/web/src/components/app/split-layout/tests/previewPersistence.test.ts` and `layoutUrlSync.test.ts` cover preview index remapping and URL sync.

## Prior art

None found.

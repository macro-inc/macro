---
pr: 3174
title: "fix(ui):  small bugs, theme stuff, icon stuff, dropdown stuff"
date: 2026-05-11
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/component/settings/Mcp.tsx"
  - "js/app/packages/channel/Input/ActionButton.tsx"
  - "js/app/packages/channel/Input/InputActions.tsx"
  - "js/app/packages/channel/Input/SendAction.tsx"
  - "js/app/packages/channel/Input/tests/input-slots.test.tsx"
  - "js/app/packages/core/component/AI/component/McpSetupCards.tsx"
  - "js/app/packages/core/component/AI/component/input/SendMessageButton.tsx"
  - "js/app/packages/core/component/FormControls/DropdownMenu.tsx"
  - "js/app/packages/queries/soup/normalized-cache/normalizer.ts"
  - "js/app/packages/theme/components/ThemeEditorBasic.tsx"
  - "js/app/packages/theme/utils/themeUtils.ts"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix(ui):  small bugs, theme stuff, icon stuff, dropdown stuff

[#3174](https://github.com/macro-inc/macro/pull/3174), merged 2026-05-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Update the search filter combobox layout in `searchable-multi-select.tsx` and the account panel sizing in `settings/Account.tsx`. Adjust the channel input actions and send icons, and update the shared `DropdownMenu.tsx`.

## How it was found

_not recorded_

## Prevention

Update the channel input slot tests in `channel/Input/tests/input-slots.test.tsx`.

## Prior art

None found.

---
pr: 6975
title: "fix(web): mobile settings sheet survives menu dismissal, More models opens in place, no API Keys on mobile, Agents/Runtimes tabs keep scroll"
date: 2026-09-25
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/features/settings/AgentSettings.test.tsx"
  - "apps/web/src/features/settings/AgentSettings.tsx"
  - "apps/web/src/features/settings/MobileSettingsSheet.test.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
  - "apps/web/src/lib/core/constant/settingsTabsConfig.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(web): mobile settings sheet survives menu dismissal, More models opens in place, no API Keys on mobile, Agents/Runtimes tabs keep scroll

[#6975](https://github.com/macro-inc/macro/pull/6975), merged 2026-09-25.

## Symptom

Tapping outside a menu in mobile settings could close the whole drawer. The More Models submenu could also run off the screen.

## Root cause

The menu blocked body pointer events, so the tap targeted the document element and looked outside to the drawer. The model picker placed its submenu beside the first menu even at phone width.

## Fix

In `MobileDrawer.tsx`, an outside event on the document element is ignored so the menu can dismiss first. `ModelCatalogPicker.tsx` drills into More Models in place on phones. `AgentSettings.tsx` also keeps the scroll host during section changes.

## How it was found

A screenshot in the PR context showed the mobile settings issues.

## Prevention

The mobile settings, model picker, and agent settings tests cover drawer dismissal, in-place menu navigation, and scroll retention.

## Prior art

None found.

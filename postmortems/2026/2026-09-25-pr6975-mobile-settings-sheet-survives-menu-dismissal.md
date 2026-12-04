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
source: backfilled
---

# fix(web): mobile settings sheet survives menu dismissal, More models opens in place, no API Keys on mobile, Agents/Runtimes tabs keep scroll

[#6975](https://github.com/macro-inc/macro/pull/6975), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `bunx vitest run` on the affected suites (model picker, mobile settings sheet, model selectors, settings tabs, Agents, Harness, AgentSettings). New coverage: the sheet ignores the `<html>`-targeted pointer and still closes on a real outside tap; the picker drills in and back at phone width; the section swap keeps `scrollTop`. Each new test fails against the old behavior.
- Exercised the local stack in Chromium (iPhone emulation and 1280px desktop): theme menu inside the settings sheet, tap out (sheet stays), settings list (no API Keys row), the model picker's More models at 390px and 1280px, and Agents ↔ Runtimes at a 260px/360px scroll offset (offset unchanged; it reset to 0 before).
- `just check`, `bun run check`.


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-e9160d1b-34cf-4ad3-b91d-91c68a93a37f?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-e9160d1b-34cf-4ad3-b91d-91c68a93a37f&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

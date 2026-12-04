---
pr: 8972
title: "fix(agents): align model selector and speed button heights"
date: 2026-10-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ModelSelector.tsx"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/SpeedToggle.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): align model selector and speed button heights

[#8972](https://github.com/macro-inc/macro/pull/8972), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The session composer's model pill was 24px tall on desktop beside a 33.75px speed button, making the controls look uneven.

MACRO-01a18097-2cda-7d4d-93fe-8b367a37bfa4

## Fix

- Use the existing `md` / `icon-md` button size pair for both agent model selectors and the speed toggle: 32px on desktop and the shared 36px minimum on touch. Keep the existing centered control rows.
- Let the shared model picker accept a button size for its desktop and mobile triggers; retain the existing default for other callers.
- Remove composer model trigger height overrides and document the desktop, phone, and tablet alignment check in the app agent guide.
- Use existing size tokens rather than adding a composer-specific token. Keep this small visual fix covered by the existing interaction suites and browser measurements instead of adding class-name tests.

Before/after proof uses the production model selectors and speed toggle in an isolated browser fixture with sample data. Both controls share their vertical center; model search, selection, and fast-mode toggling remain usable on desktop, phone, and tablet.

| Viewport | Before | After |
| --- | --- | --- |
| Desktop |  |  |
| Phone |  |  |
| Tablet |  |  |

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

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
source: enriched
---

# fix(agents): align model selector and speed button heights

[#8972](https://github.com/macro-inc/macro/pull/8972), merged 2026-10-28.

## Symptom

The session composer showed the model selector at a different height from the adjacent speed button.

## Root cause

The model selection and speed controls used different height overrides and size variants.

## Fix

Use `md` and `icon-md` sizes for the composer controls. Let `ModelCatalogPicker` accept a trigger size on desktop and mobile and remove the composer-specific height overrides.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8865](https://github.com/macro-inc/macro/pull/8865): It restored the shared model selector used by the composer.

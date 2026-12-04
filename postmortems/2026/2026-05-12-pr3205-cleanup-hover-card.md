---
pr: 3205
title: "fix(ui): cleanup hover card"
date: 2026-05-12
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/components/MockAppChrome.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/review-pay.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/list-property-value.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/channel/Message/ReactionChip.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/status/Wordcount.tsx"
  - "js/app/packages/core/component/Properties/component/propertyValue/CondensedPropertyValue.tsx"
  - "js/app/packages/core/component/Properties/component/propertyValue/PropertyTooltip.tsx"
  - "js/app/packages/entity/src/components/Badges.tsx"
  - "js/app/packages/entity/src/composed/list-entity/call.tsx"
  - "js/app/packages/ui/components/HoverCard.tsx"
  - "js/app/packages/ui/index.ts"
severity: user-facing
source: enriched
---

# fix(ui): cleanup hover card

[#3205](https://github.com/macro-inc/macro/pull/3205), merged 2026-05-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`MockAppChrome.tsx`, `list-property-value.tsx`, `BaseInput.tsx`, and `ReactionChip.tsx` move hover cards to explicit `HoverCard.Trigger` and `HoverCard.Content` children. The new structure lets each caller declare its trigger, content, and placement directly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

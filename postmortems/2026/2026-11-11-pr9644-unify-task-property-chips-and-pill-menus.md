---
pr: 9644
title: "fix(property): unify task property chips and pill menus"
date: 2026-11-11
area: "property"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/src/features/block-md/component/InlinePropertyValue.project.test.tsx"
  - "apps/web/src/features/block-md/component/InlinePropertyValue.test.tsx"
  - "apps/web/src/features/block-md/component/InlinePropertyValue.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/component/EntityLinkPill.test.tsx"
  - "apps/web/src/features/property/component/EntityLinkPill.tsx"
  - "apps/web/src/features/property/component/PropertyValuePill.tsx"
  - "apps/web/src/features/property/component/SourceLinkPill.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/features/property/side-panel/properties/PropertyRowActions.tsx"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
severity: user-facing
source: enriched
---

# fix(property): unify task property chips and pill menus

[#9644](https://github.com/macro-inc/macro/pull/9644), merged 2026-11-11.

## Symptom

A task's Project pill offered no way to unlink it, some single-entity chips opened the editor instead of the entity, and side-panel pins could misalign.

## Root cause

Property surfaces used different actions for opening, unlinking, and removing values, and some rows collapsed empty action slots.

## Fix

`InlinePropertyValue.tsx` unlinks entity values through the property update path. Entity pills separate entity opening from editing, and side-panel rows reserve fixed action slots.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/component/EntityLinkPill.test.tsx` and `apps/web/src/features/block-md/component/InlinePropertyValue.test.tsx` cover pill interactions.

## Prior art

None found.

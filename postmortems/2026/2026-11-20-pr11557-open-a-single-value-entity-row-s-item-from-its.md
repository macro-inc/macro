---
pr: 11557
title: "fix(property): open a single-value entity row's item from its name"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/component/EntityLinkPill.test.tsx"
  - "apps/web/src/features/property/component/EntityLinkPill.tsx"
  - "apps/web/src/features/property/component/ProjectLinkPill.test.tsx"
  - "apps/web/src/features/property/component/ProjectLinkPill.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.single-entity.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(property): open a single-value entity row's item from its name

[#11557](https://github.com/macro-inc/macro/pull/11557), merged 2026-11-20.

## Symptom

A populated single-value entity property in the side panel opened its picker instead of the referenced item. A read-only viewer could not open it there.

## Root cause

In `EntityPropertiesSection.tsx`, the single pill bound its entire surface to the picker, with a dedicated exception for the task Project field.

## Fix

Use `EntityLinkPill` for supported references and `ProjectLinkPill` for any project value. Keep navigation on the label and expose the picker caret only when editing is allowed.

## How it was found

_not recorded_

## Prevention

Add single-value and pill tests in `EntityPropertiesSection.single-entity.test.tsx`, `EntityLinkPill.test.tsx`, and `ProjectLinkPill.test.tsx`.

## Prior art

- [#11542](https://github.com/macro-inc/macro/pull/11542): Applied the same chip navigation behavior to collection properties.

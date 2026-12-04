---
pr: 9102
title: "fix(properties): align pin and remove actions"
date: 2026-10-29
area: "properties"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/src/components/ui/components/Button.docs.tsx"
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/features/property/core/Root.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
severity: user-facing
source: backfilled
---

# fix(properties): align pin and remove actions

[#9102](https://github.com/macro-inc/macro/pull/9102), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Property-row pin and remove controls need consistent sizing, emphasis, and visibility without coupling the fix to the broader side-panel redesign.

## Fix

- Match pin and add-value actions at 24px with 16px glyphs and extra-muted resting ink.
- Keep pin visible, use accent ink when pinned, and preserve the shared ghost hover treatment without a persistent selected fill.
- Place add before pin without a gap; retain hover/focus/touch reveal for removal.
- Use a shared danger-ghost Button variant and tooltip for removal.
- Keep permission checks and existing mutation callbacks, and restore editor focus to value triggers rather than row actions.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

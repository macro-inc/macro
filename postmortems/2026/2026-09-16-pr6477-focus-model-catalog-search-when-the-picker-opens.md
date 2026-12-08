---
pr: 6477
title: "fix(agents): focus model catalog search when the picker opens"
date: 2026-09-16
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): focus model catalog search when the picker opens

[#6477](https://github.com/macro-inc/macro/pull/6477), merged 2026-09-16.

## Symptom

Opening the agent model picker could leave the search field unfocused, requiring a second click before typing.

## Root cause

Kobalte deferred focus to the menu collection after the picker's microtask focused the input.

## Fix

In `ModelCatalogPicker.tsx`, defer the search focus through a timeout and animation frame. Check that the current input is still connected before focusing it.

## How it was found

_not recorded_

## Prevention

Added open and reopen focus coverage in `ModelCatalogPicker.test.tsx`, including deferred menu autofocus.

## Prior art

None found.

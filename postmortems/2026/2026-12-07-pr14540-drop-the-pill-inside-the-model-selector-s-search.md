---
pr: 14540
title: "fix(agents): drop the pill inside the model selector's search field"
date: 2026-12-07
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/shared/model-selection-list.tsx"
severity: user-facing
source: written
---

# fix(agents): drop the pill inside the model selector's search field

[#14540](https://github.com/macro-inc/macro/pull/14540), merged 2026-12-07.

## Symptom

On desktop, the model selector's "Search agents and models" field showed a
second rounded pill inside its box, which read as a stray mobile style.

## Root cause

The field's wrapper draws the frame, but the `Input` inside it kept the default
`outline` variant. That variant adds `not-touch:elevated` (a glass edge and
shadow) and `rounded-full`; the `shadow-none` passed in `class` does not
override a variant-prefixed custom utility, so desktop painted the input's own
pill inside the wrapper. Touch devices skip `not-touch:`, so phones looked fine.

## Fix

The search input uses `variant="bare"`, the variant meant for a parent that owns
the control's frame and focus treatment, and drops the class overrides that
tried to strip the outline by hand.

## How it was found

User report with a screenshot, reproduced in the agents-view browser fixture by
reading the input's computed `box-shadow`.

## Prevention

Verified in the agents-view fixture by reading the input's computed
`box-shadow` before (elevated edges) and after (`none`). No spec was kept: FE-81
now bars new browser specs under `apps/web/src/`. Composed inputs should pick
`variant="bare"` rather than overriding the outline variant with classes.

## Prior art

- [#7141](https://github.com/macro-inc/macro/pull/7141): changed the core
  `Input` shape; shape and frame belong to the variant, not to caller classes.

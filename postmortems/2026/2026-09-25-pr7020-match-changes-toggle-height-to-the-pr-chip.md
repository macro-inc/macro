---
pr: 7020
title: "fix(web): match Changes toggle height to the PR chip"
date: 2026-09-25
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-changes/components/ChangesToggleButton.tsx"
severity: user-facing
source: enriched
---

# fix(web): match Changes toggle height to the PR chip

[#7020](https://github.com/macro-inc/macro/pull/7020), merged 2026-09-25.

## Symptom

The Changes toggle in the agent session header was four pixels shorter than the adjacent pull request chip.

## Root cause

The toggle used the small Button frame, while the chip used `h-7`.

## Fix

Add `h-7` to the class in `ChangesToggleButton.tsx`. The class overrides the small variant's height for this button.

## How it was found

A before-and-after browser check measured the toggle at 24 pixels beside a 28-pixel chip.

## Prevention

No new regression test added.

## Prior art

None found.

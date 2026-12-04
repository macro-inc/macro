---
pr: 8888
title: "fix(agents): hide empty card when advanced settings collapse"
date: 2026-10-27
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(agents): hide empty card when advanced settings collapse

[#8888](https://github.com/macro-inc/macro/pull/8888), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Collapsing Advanced in the agent editor leaves its empty padded card visible beneath the heading.

## Fix

- Hide the section surface together with its controls when Advanced is collapsed, keeping the heading, summary, and Show action visible.
- Preserve selected options through Hide → Show and document the collapsed state.

Screenshots use the real editor with test data: [desktop](https://gab-dev.tail90e751.ts.net/agent-settings-empty-row/desktop.png) · [phone](https://gab-dev.tail90e751.ts.net/agent-settings-empty-row/phone.png).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

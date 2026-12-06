---
pr: 5217
title: "fix: stack Color Theme settings rows at narrow container widths"
date: 2026-07-27
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Appearance.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
severity: user-facing
source: enriched
---

# fix: stack Color Theme settings rows at narrow container widths

[#5217](https://github.com/macro-inc/macro/pull/5217), merged 2026-07-27.

## Symptom

The Color Theme picker and descriptions cramped each other in a narrow Appearance panel.

## Root cause

The rows in `settings/primitives.tsx` used a fixed horizontal arrangement.

## Fix

The Appearance theme card becomes a container, and its rows opt into `stackOnNarrow`. `SettingsRow` stacks the picker below the description under the implemented 460 px breakpoint.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4768](https://github.com/macro-inc/macro/pull/4768): Added the picker tools that share this row.

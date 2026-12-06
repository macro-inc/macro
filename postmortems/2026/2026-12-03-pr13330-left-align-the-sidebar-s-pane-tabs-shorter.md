---
pr: 13330
title: "fix(teammates): left-align the sidebar's pane tabs, shorter creator hero line"
date: 2026-12-03
area: "teammates"
crates:
  - "web"
paths:
  - "apps/web/src/features/teammate-sidebar/views/shared/teammate-sidebar-body.tsx"
  - "apps/web/src/lib/i18n/locales/en/agent-creator.ts"
severity: user-facing
source: enriched
---

# fix(teammates): left-align the sidebar's pane tabs, shorter creator hero line

[#13330](https://github.com/macro-inc/macro/pull/13330), merged 2026-12-03.

## Symptom

The teammate sidebar tabs were centered beneath left-aligned content, and the creator's introduction was long.

## Root cause

`AgentTeammateBody` set `justify-center` on the tab row and the English description contained two sentences.

## Fix

Left-align the tabs in `teammate-sidebar-body.tsx`. Shorten the English introduction in `agent-creator.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

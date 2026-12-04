---
pr: 5174
title: "fix(crm): keep board drag-and-drop working while searching"
date: 2026-07-24
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/views/companies/CompanyKanban.tsx"
severity: user-facing
source: backfilled
---

# fix(crm): keep board drag-and-drop working while searching

[#5174](https://github.com/macro-inc/macro/pull/5174), merged 2026-07-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On the CRM Companies board, dragging cards between stage columns stopped working whenever the search bar was used to narrow the results — drops silently did nothing, and matches lost their stage grouping.

Two root causes, both stemming from how search feeds the board:

1. **Search results carry no CRM properties.** The search-service company mapper builds `crm_company` entities without `properties`, so `resolveStage` resolved every match to "No stage" — cards lost their real columns, and closed-stage drag gating couldn't apply.
2. **Search rows bypass the normalized soup cache** (`meta: { normalize: false }`). The stage-save mutation's optimistic update writes through the normalized cache, so a drop never reached the rendered search rows — the card just stayed put.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

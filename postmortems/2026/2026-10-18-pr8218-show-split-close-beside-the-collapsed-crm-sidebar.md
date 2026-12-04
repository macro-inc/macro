---
pr: 8218
title: "fix(crm): show split close beside the collapsed CRM sidebar toggle"
date: 2026-10-18
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): show split close beside the collapsed CRM sidebar toggle

[#8218](https://github.com/macro-inc/macro/pull/8218), merged 2026-10-18.

## Symptom

A CRM pipeline or companies split had no Close button when its sidebar was collapsed or moved into the narrow-layout menu.

## Root cause

CRM supplied its own navigation toggle and rendered Close only in the sidebar header.

## Fix

`crm-workspace.tsx` puts `SplitPanel.CloseButton` before the navigation toggle in a control group. That group covers both the collapsed desktop sidebar and the narrow navigation menu.

## How it was found

A user reported the missing close action in split view.

## Prevention

`apps/web/src/features/crm/views/crm-workspace.test.tsx` verifies Close precedes the expand control on a collapsed pipeline split.

## Prior art

None found.

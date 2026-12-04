---
pr: 6041
title: "fix(crm): show retired stage names in list cells"
date: 2026-08-30
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors-property/property-helpers.test.ts"
  - "apps/web/src/features/property/utils/formatting.ts"
severity: user-facing
source: backfilled
---

# fix(crm): show retired stage names in list cells

[#6041](https://github.com/macro-inc/macro/pull/6041), merged 2026-08-30.

## Symptom

_not recorded_

## Root cause

PR #4822 trimmed Qualified, Trial, and Negotiation out of the default stage picker. Group headers still resolve those ids through `getPropertyOptionLabel`, so a Negotiation group still says Negotiation. List cells go through `soupPropertyToProperty` → `formatPropertyValue` → `formatOptionValueById`, and that last step used only `property.options`. After the trim, `SYSTEM_PROPERTY_OPTIONS` for Stage is `COMPANY_STAGE_OPTIONS` (Lead, Demo, Customer, Churned). A stored Negotiation id therefore printed as `00000001-0000-0000-0010-000000000005`.

The picker should stay trimmed. The Set-stage modal reads `property.options`. Putting `ALL_COMPANY_STAGE_OPTIONS` back on `SYSTEM_PROPERTY_OPTIONS` would offer retired stages again.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Isolated vitest on `property-helpers.test.ts`: 7 passed, including the three retired stage ids.

Customers list on the local stack, List mode, Group by Stage. gloxco Stage cell shows Negotiation, not the option id. OSC still shows Customer. Qualco and Trialco show Qualified and Trial.

[gloxco Stage cell shows Negotiation](https://cursor.com/agents/bc-4396d190-e94c-4acf-b559-1c112500d71e/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fgloxco_stage_cell_shows_negotiation.webp)
[customers_list_retired_stage_cells_show_names.mp4](https://cursor.com/agents/bc-4396d190-e94c-4acf-b559-1c112500d71e/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcustomers_list_retired_stage_cells_show_names.mp4)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-4396d190-e94c-4acf-b559-1c112500d71e?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-4396d190-e94c-4acf-b559-1c112500d71e&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_

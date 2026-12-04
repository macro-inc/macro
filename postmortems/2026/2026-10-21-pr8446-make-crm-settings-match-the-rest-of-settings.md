---
pr: 8446
title: "fix(crm): make CRM settings match the rest of Settings"
date: 2026-10-21
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/stage-icon.tsx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/core/team-config.ts"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/primitives/stage-editor.ts"
  - "apps/web/src/features/crm/primitives/team-config.ts"
  - "apps/web/src/features/crm/queries/team-config.ts"
  - "apps/web/src/features/crm/views/crm-settings.test.tsx"
  - "apps/web/src/features/crm/views/crm-settings.tsx"
  - "apps/web/src/features/crm/views/use-crm.ts"
  - "apps/web/src/features/settings/core/settings-search.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(crm): make CRM settings match the rest of Settings

[#8446](https://github.com/macro-inc/macro/pull/8446), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Pilot feedback on CRM settings: the page "looks weird/bad and isn't really relevant". Two causes:

- **Its content predates pipelines.** "Deal stages" was described as "the pipeline stages deals move through on the CRM board", but #7787 removed the company board, and every pipeline now has its own Stage column. The team stage set is now two things: the Stage property on companies, and the stages copied into each new pipeline. "Closed stages" only fed the removed board's closed-deal move restriction: `canMoveClosedDeals` has no callers, and the backend stores the ids but nothing reads them. Its copy also pointed at a Permissions section that no longer exists.
- **It didn't look like other settings pages.** A red "Disable CRM" button was the first control on the page. Stage names were a column of pill inputs. Every stage got the same accent dot instead of its color. The dialogs were hand-rolled, and permission explanations lived only in tooltips, which never show on touch.

## Fix

- **Team CRM switch.** General is now one `Team CRM` row with a ToggleSwitch, like the rows in Notifications and Integrations. When an admin flips it, the same dialogs as before appear: backfill or start fresh to enable, and typing `Disable CRM` to purge. Members see the switch disabled, with the reason in the row's description.
- **Stages.** The section is renamed from Deal stages and now says what it controls: "The Stage options on companies. New pipelines start with these stages." Each row shows the stage's color as used in the CRM list groups and filters (`CrmStageIcon`). Customize and Reset to defaults sit in the section header. Customized stages are renamed inline in a borderless field. Reorder, delete, and add work as before: a drag handle or arrow keys on desktop, up/down buttons on touch.
- **Dialogs.** Delete stage and Reset use the shared `@ui` ConfirmDialog, which becomes a drawer on phones. The delete copy no longer mentions the board.
- **Closed stages removed** from the page, the stage editor, the CRM context, and the web team-config model. The settings search entries and `docs/agent-guide/settings.md` use the new labels.
- **Tests.** `crm-settings.test.tsx` covers enabling, typed disabling, the read-only member view, customizing, renaming, and deleting.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/views/crm-settings.test.tsx`

## Prior art

_not recorded_

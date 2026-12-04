---
pr: 13264
title: "fix(agent-creator): keep the step card one height"
date: 2026-12-03
area: "agent-creator"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-creator/AGENTS.md"
  - "apps/web/src/features/agent-creator/components/character-steps.tsx"
  - "apps/web/src/features/agent-creator/components/confirm-step.tsx"
  - "apps/web/src/features/agent-creator/components/creator-footer.tsx"
  - "apps/web/src/features/agent-creator/components/name-step.tsx"
  - "apps/web/src/features/agent-creator/views/shared/creator-form.tsx"
  - "apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts"
  - "apps/web/src/lib/i18n/locales/en/agent-creator.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(agent-creator): keep the step card one height

[#13264](https://github.com/macro-inc/macro/pull/13264), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Moving between the agent creator's steps changed the card's height, so the footer jumped, and leaving Face added a saving line that pushed the layout down.

## Fix

- Every step stays mounted in one grid cell; inactive ones are invisible, aria-hidden and inert, so the card is as tall as its tallest step.
- Saving the picture shows on Next (spinner, "Saving…"); the failed save's row and its actions sit in space that is always reserved.
- One spacing scale: heading and hint, then controls, at the same gaps on every step.
- Role and personality fields keep a fixed height (autoResize measures before a hidden step has its width).
- The team-agents browser suite asserts the footer's position on every step and while the picture saves, at 1440 and 390 wide.

Footer top (px in the pane's scrolled content):

| | Name | Face | Face, saving | Role | Personality | Confirm |
| --- | --- | --- | --- | --- | --- | --- |
| Desktop, before | 566 | 604 | 620 | 605 | 625 | 648 |
| Desktop, after | 636 | 636 | 636 | 636 | 636 | 636 |
| Phone, before | 550 | 625 | 641 | 597 | 621 | 662 |
| Phone, after | 663 | 663 | 663 | 663 | 663 | 663 |

<details><summary>Screenshots, before and after</summary>

| | Before | After |
| --- | --- | --- |
| desktop name |  |  |
| desktop face |  |  |
| desktop face, saving |  |  |
| desktop face, failed |  |  |
| desktop role |  |  |
| desktop personality |  |  |
| desktop confirm |  |  |
| phone name |  |  |
| phone face |  |  |
| phone face, saving |  |  |
| phone face, failed |  |  |
| phone role |  |  |
| phone personality |  |  |
| phone confirm |  |  |

</details>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts`

## Prior art

_not recorded_

---
pr: 13457
title: "fix(calendar): say what each team sharing level shares"
date: 2026-12-03
area: "calendar"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/calendar-team/components/team-sharing-settings.tsx"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "apps/web/tests/calendar-team/browser.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): say what each team sharing level shares

[#13457](https://github.com/macro-inc/macro/pull/13457), merged 2026-12-03.

## Symptom

Calendar settings said teammates could see events through Event details even though the team overlay had been removed.

## Root cause

The option descriptions in `team-sharing-settings.tsx` still described the old visible calendar surface.

## Fix

Move the descriptions into the calendar translations and describe the actual sharing for each level, including out-of-office titles and agent access. Add the same explanation to the calendar help page.

## How it was found

_not recorded_

## Prevention

`apps/web/tests/calendar-team/browser.ts` checks the revised Busy blocks and Event details descriptions.

## Prior art

None found.

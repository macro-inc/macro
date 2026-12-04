---
pr: 11587
title: "fix(mentions): show the time on a date chip written for a moment"
date: 2026-11-20
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DateMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DateMention.tsx"
  - "apps/web/src/lib/core/util/dateMention.test.ts"
  - "apps/web/src/lib/core/util/dateParser.ts"
  - "apps/web/src/lib/core/util/dateSearch/useDateSearch.test.ts"
  - "apps/web/src/lib/core/util/dateSearch/useDateSearch.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(mentions): show the time on a date chip written for a moment

[#11587](https://github.com/macro-inc/macro/pull/11587), merged 2026-11-20.

## Symptom

Date chips for timed availability showed only the day and opened a date-only picker.

## Root cause

The shared `DateMention` decorator ignored the time and stored display label and always formatted a relative day.

## Fix

Use `formatMentionLabel` in `DateMention.tsx`. Show the local day and time for timed labels with timestamp values and preserve day-only rendering for other chips.

## How it was found

_not recorded_

## Prevention

Cover date label and picker handling in `DateMention.test.tsx`, `dateMention.test.ts`, and `useDateSearch.test.ts`.

## Prior art

None found.

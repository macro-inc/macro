---
pr: 9508
title: "fix(web): restore ordinary hyperlink colors"
date: 2026-11-04
area: "web"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-pr/side-panel/github-pull-request.tsx"
  - "apps/web/src/features/calendar-team/components/team-event-details.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/email-message/components/calendar-invite-card.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/WebFetch.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/theme.ts"
severity: user-facing
source: backfilled
---

# fix(web): restore ordinary hyperlink colors

[#9508](https://github.com/macro-inc/macro/pull/9508), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Ordinary hyperlinks inherited the surrounding text color, making them harder to distinguish from prose.

## Fix

- Restore existing link colors in Markdown renderers and editors, calendar descriptions and previews, invitation cards, and external text links in PR details and web-fetch results.
- Preserve mention decorator styling, neutral icon actions, and the current underlines.
- Document the distinction between ordinary hyperlinks and mention styling.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

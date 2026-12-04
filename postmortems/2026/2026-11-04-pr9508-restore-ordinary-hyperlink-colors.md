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
source: enriched
---

# fix(web): restore ordinary hyperlink colors

[#9508](https://github.com/macro-inc/macro/pull/9508), merged 2026-11-04.

## Symptom

Ordinary links used surrounding text colors and were difficult to distinguish from prose.

## Root cause

Markdown styles and individual link components used inherited or ink colors in place of the theme link tokens.

## Fix

Restore link, hover and visited colors where applicable in Markdown, event details, invitation cards, PR details and web-fetch results. Keep mention decorators on their separate styling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#9459](https://github.com/macro-inc/macro/pull/9459): Earlier change that made reading links match adjacent text.

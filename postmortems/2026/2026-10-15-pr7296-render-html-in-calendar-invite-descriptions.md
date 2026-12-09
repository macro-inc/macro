---
pr: 7296
title: "fix(email): render HTML in calendar invite descriptions"
date: 2026-10-15
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/EmailInvitation.docs.tsx"
  - "apps/web/src/features/calendar/utils/calendar-description-sanitizer.ts"
  - "apps/web/src/features/calendar/utils/calendar-description.ts"
  - "apps/web/src/features/email-message/components/calendar-invite-card.test.tsx"
  - "apps/web/src/features/email-message/components/calendar-invite-card.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/autoLink.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/linksPlugin.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(email): render HTML in calendar invite descriptions

[#7296](https://github.com/macro-inc/macro/pull/7296), merged 2026-10-15.

## Symptom

Email calendar invitations displayed raw HTML tags in provider descriptions.

## Root cause

The invitation card rendered description text without the shared calendar HTML sanitizer.

## Fix

Extract the sanitizer and link matching from editor dependencies and render sanitized descriptions in `calendar-invite-card.tsx`. Keep plain-text formatting and route link clicks through the host action. Remove the machine-specific build symlink that blocked CI.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-message/components/calendar-invite-card.test.tsx` covers formatting, unsafe markup, link actions, and updated invitation details.

## Prior art

None found.

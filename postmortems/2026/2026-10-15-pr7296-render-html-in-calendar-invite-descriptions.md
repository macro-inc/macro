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
source: backfilled
---

# fix(email): render HTML in calendar invite descriptions

[#7296](https://github.com/macro-inc/macro/pull/7296), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Calendar invitation descriptions containing provider HTML previously displayed raw tags in email. Render them with the existing calendar sanitizer so emphasis, links, and lists are readable while active markup and unsafe URLs are removed. Plain-text line breaks and literal angle brackets remain visible, and description links use the host's existing link-opening action.

Separate the sanitizer and shared link matching from editor/runtime imports so the invitation card remains independently renderable and testable. Preserve the existing helper exports and sanitization rules. Add rich/plain-text gallery examples and regression coverage for formatting, unsafe content, link actions, and updated calendar details. Remove an accidentally committed machine-specific `target` symlink that prevented CI builds and tests from starting.

Validation:
- 470 email tests across 64 files passed.
- 30 calendar-description and editor-link tests passed.
- TypeScript and `just check` passed (existing card-complexity warning only).
- Chromium component fixture verified at desktop and 390px mobile widths: formatted HTML, list styling, expansion/collapse, host and fallback link actions, HTML whitespace, plain-text line breaks/angle brackets, removed active HTML, and no horizontal overflow.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-message/components/calendar-invite-card.test.tsx`

## Prior art

_not recorded_

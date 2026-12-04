---
pr: 10824
title: "fix(database): list recent emails in an email column's @ picker"
date: 2026-11-18
area: "database"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useEmailSearchMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useEmailSearchMention.ts"
severity: user-facing
source: enriched
---

# fix(database): list recent emails in an email column's @ picker

[#10824](https://github.com/macro-inc/macro/pull/10824), merged 2026-11-18.

## Symptom

An email-reference cell opened its mention picker with “No results” until the user typed three characters.

## Root cause

The cell starts with a bare mention trigger, but its email-only source relied on search, which rejects short terms.

## Fix

`useEmailSearchMention.ts` uses recent email threads for short input in email-only menus. `MentionsMenu.tsx` opts into that behavior for the email-only picker.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useEmailSearchMention.test.ts` covers recent email suggestions and search transitions.

## Prior art

- [#9162](https://github.com/macro-inc/macro/pull/9162): seeded the reference cell editor with the mention trigger.

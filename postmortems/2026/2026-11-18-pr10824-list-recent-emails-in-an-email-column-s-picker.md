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
source: backfilled
---

# fix(database): list recent emails in an email column's @ picker

[#10824](https://github.com/macro-inc/macro/pull/10824), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

In a database column that references email threads, typing `@` in a cell showed
"No results", so no further email could be linked from the picker. The column's
picker offers only the `emails` source, and email mentions came solely from the
search service, which takes queries of three or more characters
(`validateSearchServiceText`). The cell editor is seeded with `@` (#9162), so the
term starts empty: no request is sent, the list is empty, and the menu reports
no results until the user types three letters.

## Fix

For an email-only menu, the picker's source depends on how much has been typed:

```
0-2 characters ──► Quick Access email bucket has threads? ──yes──► Quick Access rows
                                    │ no (bucket needs the GraphQL cache)
                                    └──────────────────────────► newest REST Soup threads
3+ characters ───────────────────────────────────────────────────► search service (unchanged)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useEmailSearchMention.test.ts`

## Prior art

_not recorded_

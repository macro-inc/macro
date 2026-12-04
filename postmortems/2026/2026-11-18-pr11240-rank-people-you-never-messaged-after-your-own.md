---
pr: 11240
title: "fix(command): rank people you never messaged after your own results in Cmd+K"
date: 2026-11-18
area: "command"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/lib/core/util/name-match-score.ts"
  - "apps/web/src/lib/core/util/recipient-match-rank.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(command): rank people you never messaged after your own results in Cmd+K

[#11240](https://github.com/macro-inc/macro/pull/11240), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Cmd+K listed people the viewer never talked to above the viewer's own projects, channels, documents and agents. A contact whose name starts with the query tied with a channel or project that starts with it, and the "Macro users and DMs first among equal matches" tiebreak then put every such person on top, so typing a common word filled the first rows with email-only contacts. The people window already leads with people the viewer messages (people policy 6), but Cmd+K re-ranked people by name alone.

## Fix

`rankCommandSearchItems` (desktop Cmd+K and phone name search) sorts in three groups, then by the existing keys within each:

```
1. word matches, own results and known people   name tier → teammates → Macro users/DMs → score
2. word matches, people never talked to         same keys
3. mid-word contains, then letters in order     tier → known before strangers → same keys
```

- A word match is a row whose name has a word starting with each typed term: the native word-prefix rule, covering exact names, first names, prefixes and later words such as a last name.
- A known person is a teammate or someone with a direct message: a DM row, or a person with an interaction time, which the people window takes only from DMs. CRM contacts and email-only correspondents are never known.
- A stranger with an exact name match still ranks below the viewer's own results and the people they know. The People tab is the same ranking over people only.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/rank-command-search-items.test.ts`

## Prior art

_not recorded_

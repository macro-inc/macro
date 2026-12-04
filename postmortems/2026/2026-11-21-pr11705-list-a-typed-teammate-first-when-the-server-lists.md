---
pr: 11705
title: "fix(people): list a typed teammate first when the server lists people"
date: 2026-11-21
area: "people"
crates:
  - "cache-core"
  - "client"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.test.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.ts"
  - "apps/web/src/lib/queries/contacts/directory-list.test.tsx"
  - "apps/web/src/lib/queries/contacts/directory-list.ts"
  - "apps/web/src/lib/queries/contacts/directory-query.ts"
  - "apps/web/src/lib/queries/contacts/directory.test.ts"
  - "apps/web/src/lib/queries/contacts/directory.ts"
  - "apps/web/src/lib/queries/contacts/filter-source.ts"
  - "apps/web/src/lib/queries/contacts/recipient-source.ts"
  - "apps/web/src/lib/queries/contacts/recipient-window.test.tsx"
  - "apps/web/src/lib/queries/contacts/recipient-window.ts"
  - "apps/web/src/lib/queries/contacts/use-directory.ts"
  - "apps/web/src/lib/queries/team/roster.test.tsx"
  - "apps/web/src/lib/queries/team/roster.ts"
  - "crates/client/cache-core/src/people/ranking.rs"
  - "docs/agent-guide/observability.md"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(people): list a typed teammate first when the server lists people

[#11705](https://github.com/macro-inc/macro/pull/11705), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

A browser tab without a usable local cache (an unsupported browser, or a tab that lost the cache database to another tab) reads people from the server, and so does the @ menu when its cache has not answered in time. The server filters by name or email subsequence, returns matches in contact-ID order without ranking them, and stops each search after scanning 2,000 contacts. The @ menus and the recipient pickers listed that order as if it were ranked, so typing a teammate's name or exact address showed unrelated contacts first and often did not list the teammate at all. A tab with the cache ranks the same search correctly.

## Fix

On the first page of a typed search, the server window (`readServerWindow`) reads, in parallel with the usual page, the people the text names:

- the server's exact name matches (`matching: ANY_NAME`), which cover a directory of up to 2,000 contacts;
- by ID, the viewer's team roster, or the one person a whole typed address identifies (`contactsByUserIds`). These are point lookups, so a teammate is found however large the directory is.

Those rows and the page's own rows are classified in the browser with the leading rules of the local ranking (`namedBy`): exact name or first name, each typed word starting a word of the name, a whole address by identity, part of an address by prefix. The page lists the people named first and says who they are (`page.named`). `createContactDirectoryList` then orders that first page the way the local ranking orders the same people:

```
named by the text:   direct-message partners (recent first) > teammates > everyone else
                     exact before word-start within each
then loose matches:  the same three groups; recent first among direct-message
                     partners, server order among the others
later pages:         appended below, never reordered
```

The roster is observed from the query the app shell already keeps loaded (`useTeammateIds`); a people list never fetches it. For a typed search it travels in the window's request and query key, so a roster change reads page one again; browsing leaves it out. Each extra read only adds people to rank, and the two settle separately: if one fails, or has not answered two seconds in when the page's own rows have landed, the page lists without the people it would have added and still ranks the rows it has.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts`
- `apps/web/src/lib/core/context/quickAccess/person-list.test.tsx`
- `apps/web/src/lib/queries/contacts/directory-list.test.tsx`
- `apps/web/src/lib/queries/contacts/directory.test.ts`
- `apps/web/src/lib/queries/contacts/recipient-window.test.tsx`
- `apps/web/src/lib/queries/team/roster.test.tsx`

## Prior art

_not recorded_

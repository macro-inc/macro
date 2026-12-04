---
pr: 13021
title: "fix(sdk): yield a search result once when its matches span two pages"
date: 2026-12-02
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/search/namespace.ts"
  - "packages/sdk/tests/search.test.ts"
severity: user-facing
source: backfilled
---

# fix(sdk): yield a search result once when its matches span two pages

[#13021](https://github.com/macro-inc/macro/pull/13021), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

The search service's pages now end exactly where a page's result budget runs out. An item whose matches fall on both sides of that point comes back on the next page with its remaining matches: an email thread with several matching messages, or a chat matched both by its name and by its content. `macro.search.all` passed every page straight through, so it yielded that item twice. Each copy carried one page's matches, and both counted toward `maxItems`. Channel messages (one result per message) and documents (whose chunks stay on one page) are not affected.

## Fix

`all()` remembers the items it has yielded, by result type and entity id. When a later page brings one again, it is not yielded a second time. Its matching passages are added to the `hit` already yielded, as one page lists every match of an item, and a passage both pages carry is kept once:

| Result type | Matches joined |
| --- | --- |
| document | `document_search_results` |
| email | `email_message_search_results` |
| chat | `chat_search_results` |
| project | `project_search_results` |
| calendar event | `calendar_event_search_results` |
| call | `call_search_results` |
| agent session | `agent_session_search_results` |

A channel's or company's name hit and a channel message's single hit have nothing to add.

`page()` is unchanged: it returns each page as the service sends it, for callers that page by hand.

## How it was found

_not recorded_

## Prevention

`search.test.ts`: two pages where an email thread repeats with one shared and one new message, and a chat matched by name and then by content, followed by a new document. They come back as three results, with the thread holding three messages and the chat two matches. With `maxItems: 3` they are the same three. On main the iterator yields five, and the cap ends on the repeated thread.

## Prior art

_not recorded_

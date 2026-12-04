---
pr: 11676
title: "fix(mentions): list people when the local cache does not answer"
date: 2026-11-21
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionLoadingRows.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.ts"
  - "apps/web/src/lib/core/context/quickAccess/types.ts"
  - "apps/web/src/lib/queries/contacts/directory-query.ts"
  - "apps/web/src/lib/queries/contacts/directory-window-lifecycle.test.tsx"
  - "apps/web/src/lib/queries/contacts/directory.test.ts"
  - "apps/web/src/lib/queries/contacts/directory.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(mentions): list people when the local cache does not answer

[#11676](https://github.com/macro-inc/macro/pull/11676), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

The `@` menu's people come from the local cache's contact directory. When that cache is busy or changing owner across tabs, the read can stay pending for many seconds or fail. The menu held loading rows for twelve seconds and then dropped the People section with no message and no Retry, and a typed name started another pending read with nothing shown at all. In a document body, where people come only from that read, a person could not be found by name. A second path dropped the section too: after "Couldn't load people", a read restarted by a cache owner change cleared the message while it ran.

Separately, every open drew the loading rows until the read landed, including the ordinary case where it lands in a few hundred milliseconds.

## Fix

- **People from the server when the cache is late.** The contact directory read takes an opt-in budget (`localBudgetMs`). A first page that gets no answer from the cache in that time, or whose cache read fails, reads the server's window instead: the same window contact pickers already use in a tab with no usable cache. Only the `@` menu passes a budget (`PEOPLE_CACHE_BUDGET_MS`, two seconds); every other caller waits for the cache as before.
- **One request per settled query, and no reordering.** The fallback happens inside the one read the menu already makes per settled query, and a superseded read asks the server for nothing. A read waiting on its budget is not restarted by cache-change notifications (a busy cache sends many); its page is refreshed by the next change after it lands. Offline the budget does not apply, since there is no server to read. Rows listed this way are marked (`localLate`, carried by the server continuation to further pages) and are not re-read on cache-change notifications, so the cache answering afterwards does not rank them differently under the cursor; a new query reads the cache first again. These rows carry no cache order, so the menu ranks them by name match and recency as it ranks a scoped roster.
- **Never silent.** A read still pending when the hold ends shows "Couldn't load people" with Retry, as a failed read does. A failed read no longer counts as an answer, so a read that follows it (Retry, or the cache changing owner) holds the rows again instead of clearing the message. Retry restarts the hold.
- **No loading state on an ordinary open.** The reserved rows keep their space, so nothing moves when people land, but stay blank for `LOADING_ROWS_DELAY_MS` (half a second) before they shimmer, on desktop and in the phone list.

## How it was found

_not recorded_

## Prevention

Unit tests cover the budgeted read (late cache and its further pages, refused read, healthy cache, superseded read, offline), the window not re-reading late rows or restarting a pending budgeted read on a cache change, and the hook's pending, failed, restarted and retried states plus the shimmer delay.

Walked in a browser against a hosted backend with throwaway items, at desktop width and at 390px with touch: document body and Discussion, a task Discussion, and a channel. With the cache engine stalled, people appear at 2.2–3.9 s and do not move when the engine resumes; with four tabs of one profile and after closing the tab that owns the cache, people appear instead of the section failing or vanishing; healthy opens list people at 0.2–0.8 s with no shimmer. The channel keeps its scoped roster with the engine stalled. A project Discussion was not walked.

## Prior art

_not recorded_

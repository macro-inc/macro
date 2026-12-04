---
pr: 11245
title: "fix(mentions): keep people's rows in the @ menu while they load"
date: 2026-11-18
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionLoadingRows.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionRetryRow.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/src/lib/core/user/people-before-agents.ts"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(mentions): keep people's rows in the @ menu while they load

[#11245](https://github.com/macro-inc/macro/pull/11245), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

In a task, project or document Discussion, the @ menu reads its people from the
contact directory, an asynchronous read of the local cache. Two things went wrong
on that path:

- **Agents first, then people.** Until the read answered, the menu filled
  People's rows with Macro and the other agents, then people replaced the other
  agents under the cursor. Measured on dev: about 650 ms on a cold desktop load,
  about 400 ms warm, 1.2 s cold on a phone, and 2 to 7 s on a busy desktop
  project overview.
- **People never came back.** When the cache is busy, a directory read can hit
  the cache's 10 s read timeout. A failed read is not repeated until the input
  changes, so People stayed empty, or vanished after listing people, until the
  text was retyped (reproduced on dev after View all, Escape and retyping a name).

## Fix

Until the directory first answers after the menu opens, the people list keeps
only the rows that lead every person wherever the people land (Macro, which @
menus list first). People keeps its preview rows as loading rows, so the people
take their places without anything moving:

```
before:  People  Macro | Codex | Cursor   ->   Macro | Ana | Bo
after:   People  Macro | ░░░░░ | ░░░░░    ->   Macro | Ana | Bo
```

Phones pin people above every other row and rank the rest around them, so the
phone list waits below Macro, with loading rows filling the list's height so the
menu, which sits above the composer, does not grow upward when people land.

Later reads (typing) keep the people who still match, so they do not wait again.
The hold ends at `UNANSWERED_SEARCH_LIMIT_MS`, when Cmd+K stops saying
"Searching…", and the agents are listed as before.

A failed people read is read again once by the menu itself, still holding the
rows; only when that read fails too does People say "Couldn't load people" and
offer Retry, as contact pickers and phone search do for a failed page. Retry
waits for its answer as on opening.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts`

## Prior art

_not recorded_

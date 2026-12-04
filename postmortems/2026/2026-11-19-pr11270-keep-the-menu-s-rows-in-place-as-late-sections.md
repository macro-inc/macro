---
pr: 11270
title: "fix(mentions): keep the @ menu's rows in place as late sections arrive"
date: 2026-11-19
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(mentions): keep the @ menu's rows in place as late sections arrive

[#11270](https://github.com/macro-inc/macro/pull/11270), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

After #11245, a directory-backed @ menu (task, project and document
Discussions) still moved rows under the cursor as late answers arrived. Seen
on dev at desktop and phone width:

- Booking Links come from the network after the menu opens and were listed
  first, so they landed above People 50 to 300 ms after opening and pushed
  every row, and the highlight, down.
- For a query no agent matches (`@te`), People listed nothing while the
  directory read, so it appeared above the other categories when people
  landed (about 0.8 s cold) and the highlight jumped to the first person.
- Between keystrokes the person list dropped its still-matching people for 30
  to 420 ms. That gap is in the contact window's loading state and is fixed
  by #11227; this change does not touch the contacts layer.

## Fix

- `MentionsMenu`: Booking Links are listed right after People rather than
  first, as phones already rank people above them, so they never land above
  the row Macro leads with.
- While the directory's first answer loads, People keeps its preview's rows
  as loading rows in any menu that has other sections, whether or not an agent
  matches, and the highlighted row is held meanwhile (the hold #11245 uses
  when agents wait). A menu of people alone still says "Searching…".

With #11227 merged in locally, the dev check showed no rows moving: Booking
Links landed below People with Macro still highlighted, cold `@te` kept the
highlighted row while people landed, and typing and backspacing `teo` kept
People's matching rows in every state.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx`

## Prior art

_not recorded_

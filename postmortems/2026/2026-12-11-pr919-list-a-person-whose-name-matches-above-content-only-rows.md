---
pr: 919
title: "fix(command): list a person named by the query above rows that don't match by name"
date: 2026-12-11
area: "command"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: written
---

# fix(command): list a person named by the query above rows that don't match by name

[#919](https://github.com/macro-inc/macro-internal/pull/919).

## Symptom

On a phone, typing part of a person's name in Search listed the direct message
with them near the bottom, behind hundreds of emails. Cmd+K did the same with
other items: the DM came after rows whose names didn't contain what was typed.

## Root cause

`rankCommandSearchItems` lists people outside the viewer's team, and one-to-one
DMs with them, after every row from the team, and it counted as the team's
every row the menu's matcher accepted. That matcher reads a row's whole search
text, which for mail holds its sender, and accepts letters spread across a
name. On a phone, typing the person's name matched their mail through its
sender; in Cmd+K, a prefix matched companies and agents by spread letters.
All of those ranked as the team's name matches, above the DM. Rows the matcher
didn't accept at all, kept only because the cache or the server found them,
were also listed before people outside the team.

## Fix

A row matches by name only when every typed word is in its own name, or runs
across its words from the start of one: a person's names and addresses, the
person in a one-to-one DM, a company's name and domains, any other row's title. Name
matches come first, the team's before those of people outside it; then the
rest, the team's first: rows found only by the cache or the server, through
other text such as a mail's sender or a channel's member addresses, or by
spread letters. With no team roster, name matches still lead the rest.

## How it was found

The dev check of the fix for finding DMs by name in phone channel search
listed the DM near the end of the phone's All results, and the team roster
showed the other person wasn't on the viewer's team. A first change moved only
the rows the matcher rejected and changed nothing on dev; counting the icons
of the rows above the DM showed they were mail and companies the matcher
accepted through their sender or by spread letters.

## Prevention

`rank-command-search-items.test.ts` ranks a DM with someone outside the team
against mail from them, mail that doesn't match and a team document named by
the query, and expects the document, then the DM, then the mail. It also
covers a channel found only by a member's address, a row matched by spread
letters or across words from mid-word, a company found by its domain, a DM
with a teammate found by their address, the four groups' order, and where a
person the ranking left out goes.
The two tests that pinned the old order now expect the new one; the others
from the outside-team change, such as a team document named by the query
leading an outside person, pass unchanged.

## Prior art

- #11356 (list people outside the team after the team's results) added the
  rule, counting every row the matcher accepted as a name match, the cause
  here.
- #11240 (rank people you never messaged after your own) and #9111 (rank exact
  and prefix name matches first in Cmd+K): name-match tiers decide order first,
  so a row that doesn't match the name must not outrank one that does.
- #903 (find DMs by name in phone channel search): the same symptom, a DM low
  or missing in phone name search, from another cause (the cache bucket read).

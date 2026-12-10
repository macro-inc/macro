---
pr: 793
title: "fix(mentions): list database rows only where a menu asks for them"
date: 2026-12-10
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "postmortems/2026/2026-12-10-pr793-list-database-rows-only-where-a-menu-asks-for-them.md"
severity: user-facing
source: written
---

# fix(mentions): list database rows only where a menu asks for them

[#793](https://github.com/macro-inc/macro-internal/pull/793).

## Symptom

Typing @ in a channel, document, task or email composer showed a **Database rows** section. It was full of cross-database search hits, often untitled or named after an address, that nobody meant to mention.

## Root cause

`MentionsMenu` enables every source when a caller passes no `sources`, and most composers pass none. When cross-database row mentions arrived (#450), the new `databaseRows` source joined that default. So every general @ menu searched and listed rows, not just the database cells that asked for them.

## Fix

`databaseRows` is now an opt-in source: a menu lists rows only when its `sources` name them. Database cells already do (`DatabaseTextEditor` and `databaseMentionScope`), so they keep rows. Elsewhere a row is still mentionable by pasting the link from the row record's Copy Link.

## How it was found

An internal bug report with a screenshot of the @ menu in a channel composer.

## Prevention

`MentionsMenu.test.tsx` checks that a menu without `sources` neither searches nor lists rows, and that a menu naming `databaseRows` does both. A new source that should stay out of general menus goes in `OPT_IN_SOURCES`.

## Prior art

- macro-internal #450: added cross-database row search and the `databaseRows` source to the @ menu.

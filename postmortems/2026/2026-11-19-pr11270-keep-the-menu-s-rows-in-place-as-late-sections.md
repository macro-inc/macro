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
source: enriched
---

# fix(mentions): keep the @ menu's rows in place as late sections arrive

[#11270](https://github.com/macro-inc/macro/pull/11270), merged 2026-11-19.

## Symptom

Late People or Booking Links results could move rows and the active highlight in a Discussion mentions menu.

## Root cause

Booking Links inserted ahead of People, and directory-backed People removed its preview rows during initial loading when no agent matched.

## Fix

`MentionsMenu` places Booking Links after People and keeps loading preview rows when other sections are present. It preserves the highlight during the initial directory read.

## How it was found

Dev checks at desktop and phone widths showed late results shifting the menu.

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx` updates async section and highlight coverage.

## Prior art

- [#11245](https://github.com/macro-inc/macro/pull/11245): Added the earlier loading-row and selection hold.
- [#11227](https://github.com/macro-inc/macro/pull/11227): Fixed the related gap between keystrokes in the contact window.

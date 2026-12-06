---
pr: 9050
title: "fix(command): merge people with DMs found beyond recent history"
date: 2026-10-28
area: "command"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/contact-items.ts"
  - "apps/web/src/features/command/useCommandItems.contacts.test.ts"
  - "docs/agent-guide/media/command/deduplicated-person-desktop.png"
  - "docs/agent-guide/media/command/deduplicated-person-mobile.png"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(command): merge people with DMs found beyond recent history

[#9050](https://github.com/macro-inc/macro/pull/9050), merged 2026-10-28.

## Symptom

Command-K could show the same person twice when their DM was found by name search outside recent history.

## Root cause

In `contact-items.ts`, people-to-conversation merging indexed only recent DMs.

## Fix

Include DMs returned by the current query when resolving people to conversations. Retain the matching and deduplication when more recent data or aliases arrive.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/useCommandItems.contacts.test.ts` covers typed People and All results, late CRM aliases, and recents hydration.

## Prior art

- [#8435](https://github.com/macro-inc/macro/pull/8435): It added teammates to typed search even before a DM exists.

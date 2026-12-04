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
source: backfilled
---

# fix(command): merge people with DMs found beyond recent history

[#9050](https://github.com/macro-inc/macro/pull/9050), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Typed name search can find a direct message outside the recent channel list. The person-to-conversation merge only consulted that recent list, so the same person appeared twice: once as a DM and once with their email address.

## Fix

- Include DMs from the current search results when resolving people to existing conversations.
- Cover All/People results, late CRM aliases, and subsequent recent-list hydration.
- Update search guidance and include controlled browser captures from the real desktop and mobile views.

[Desktop capture](https://github.com/macro-inc/macro/blob/gab/fix/cmdk-duplicate-people/docs/agent-guide/media/command/deduplicated-person-desktop.png) · [Phone capture](https://github.com/macro-inc/macro/blob/gab/fix/cmdk-duplicate-people/docs/agent-guide/media/command/deduplicated-person-mobile.png)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/useCommandItems.contacts.test.ts`

## Prior art

_not recorded_

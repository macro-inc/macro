---
pr: 8435
title: "fix(command): find teammates before their first direct message"
date: 2026-10-21
area: "command"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/contact-items.ts"
  - "apps/web/src/features/command/queries/entity-search.ts"
  - "apps/web/src/features/command/useCommandItems.contacts.test.ts"
  - "apps/web/src/features/command/useCommandItems.test.ts"
  - "docs/agent-guide/media/command/teammate-desktop.png"
  - "docs/agent-guide/media/command/teammate-mobile.png"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(command): find teammates before their first direct message

[#8435](https://github.com/macro-inc/macro/pull/8435), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Cmd-K excluded teammates who had no existing DM unless a CRM contact happened to resolve to them. Searching for Gabriel from a teammate's account could show only CRM contacts even though both users belonged to the same team.

## Fix

- Include known Macro users in typed **All** and **People** searches, independently of CRM. Mobile dock name search shares the same behavior.
- Resolve a person to their existing one-to-one DM and deduplicate the result while preserving name, email, and CRM alias matches. Keep group DMs separate and exclude the viewer.
- Preserve empty-query recency lists and category filtering, and document the discovery rules.

Desktop and mobile captures use a test-only person with no DM or CRM record. Selecting the row invoked the expected DM action; the write was intercepted.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/useCommandItems.contacts.test.ts`
- `apps/web/src/features/command/useCommandItems.test.ts`

## Prior art

_not recorded_

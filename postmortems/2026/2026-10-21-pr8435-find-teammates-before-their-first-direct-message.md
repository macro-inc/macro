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
source: enriched
---

# fix(command): find teammates before their first direct message

[#8435](https://github.com/macro-inc/macro/pull/8435), merged 2026-10-21.

## Symptom

Typed Command-K searches could miss teammates who had neither an existing DM nor a CRM
contact.

## Root cause

The command search assembled people from conversation and CRM matches without including
known teammates independently.

## Fix

`apps/web/src/features/command/queries/entity-search.ts` includes known users in typed
All and People searches. `contact-items.ts` resolves a person to an existing one-to-one
DM, deduplicates results, and keeps name, email, and alias matches.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/useCommandItems.contacts.test.ts` and
`useCommandItems.test.ts` cover teammate discovery and merged results.

## Prior art

None found.

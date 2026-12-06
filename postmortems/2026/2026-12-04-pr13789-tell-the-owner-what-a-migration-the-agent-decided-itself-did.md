---
pr: 13789
title: "fix(teammate): tell the owner what a migration the agent decided itself did"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/brain-migrations.md"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/migrations/available.md"
  - "packages/teammate/behavior/capabilities/migrations/config.ts"
  - "packages/teammate/behavior/capabilities/migrations/context.ts"
  - "packages/teammate/behavior/capabilities/migrations/index.ts"
  - "packages/teammate/behavior/capabilities/migrations/tell.ts"
  - "packages/teammate/behavior/capabilities/migrations/test/decide.test.ts"
  - "packages/teammate/behavior/capabilities/migrations/test/tell.test.ts"
  - "packages/teammate/behavior/events/handlers/migrations.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
severity: user-facing
source: written
---

# fix(teammate): tell the owner what a migration the agent decided itself did

[#13789](https://github.com/macro-inc/macro/pull/13789), merged 2026-12-04.

## Symptom

A teammate applied brain migration 03 to its own repository, and its owner
never heard about it.

## Root cause

Migration 03 has `ask_owner: false`. For such a migration the wake prompt
said only "decide without asking", and nothing in the runtime sent its
`owner_message`: telling the owner was left to the model, which had been told
not to ask.

## Fix

`applyMigration` and `declineMigration` gather an answer the agent made
itself to an `ask_owner: false` migration, and the runtime DMs the owner the
`owner_message` (or the reason for a decline), one DM per migrations wake.

## How it was found

The owner asked why the teammate never mentioned the migration.

## Prevention

`decide.test.ts` checks the DM for an apply and a decline the agent made
itself, and that none goes for one the owner was asked about or decided;
`tell.test.ts` checks the batching.

## Prior art

[#13462](https://github.com/macro-inc/macro/pull/13462) added template
checks and brain migrations; not the same cause.

---
pr: 13462
title: "fix(starter-agent): check the template's shape, and migrate brains to it"
date: 2026-12-03
area: "starter-agent"
crates:
  - "starter-agent"
  - "teammate"
paths:
  - "packages/starter-agent/test/__snapshots__/template.test.ts.snap"
  - "packages/starter-agent/test/template.test.ts"
  - "packages/teammate/.migrations/02/MIGRATION.md"
  - "packages/teammate/.migrations/02/main.ts"
  - "packages/teammate/.migrations/02/test/already/after/test/template.test.ts"
  - "packages/teammate/.migrations/02/test/already/before/test/template.test.ts"
  - "packages/teammate/.migrations/02/test/starter/after/test/template.test.ts"
  - "packages/teammate/.migrations/02/test/starter/before/test/__snapshots__/template.test.ts.snap"
  - "packages/teammate/.migrations/02/test/starter/before/test/template.test.ts"
severity: user-facing
source: enriched
---

# fix(starter-agent): check the template's shape, and migrate brains to it

[#13462](https://github.com/macro-inc/macro/pull/13462), merged 2026-12-03.

## Symptom

Checks in teammate repositories could fail after their owners edited standing instructions or after the shared charter changed.

## Root cause

`packages/starter-agent/test/template.test.ts` snapshotted the starter charter's exact text, including instructions that can vary by teammate.

## Fix

The starter test checks that the screen parses and that the charter layers appear in the expected order. Teammate migration 02 replaces snapshot-based versions of the test and removes their old snapshot.

## How it was found

_not recorded_

## Prevention

`packages/starter-agent/test/template.test.ts` enforces the structural contract. `packages/teammate/.migrations/02/test/` includes fixtures for both the old and already-migrated template.

## Prior art

- [#13422](https://github.com/macro-inc/macro/pull/13422): Updated the shared charter and exposed the stale copied snapshot.

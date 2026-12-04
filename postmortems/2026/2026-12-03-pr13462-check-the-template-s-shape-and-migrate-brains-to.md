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
source: backfilled
---

# fix(starter-agent): check the template's shape, and migrate brains to it

[#13462](https://github.com/macro-inc/macro/pull/13462), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Every teammate's repository (its brain) starts as `packages/starter-agent` and carries its `test/template.test.ts`. That test snapshotted the starter's charter, including the starter's standing instructions. So `bun run check` failed in every brain whose owner had given standing instructions, and in every brain again whenever Macro's charter changed. #13422 changed the charter and updated only the starter's snapshot, and one dev teammate's check now fails twice.

The sign-up changes in #13422 (charter `owner.md`, `trust.md`, `who.md`, `skills/sign-up/guidance.md`) live only in the runtime package, so they reach teammates with the next agent image and need no migration. The only brain-held file #13422 touched was that snapshot, and this PR removes the snapshot.

From the teammate fixes list (t5jt).

## Fix

- `packages/starter-agent/test/template.test.ts` checks shape instead of starting values. The screen must parse and have questions. The charter must be Macro's base, then the principles, then `AGENT.md`'s text. The snapshot is deleted.
- Brain migration 02 makes the same change in existing brains. It replaces a `test/template.test.ts` that still calls `toMatchSnapshot()` with the starter's current version and deletes `test/__snapshots__/template.test.ts.snap`. A test the brain already has, or one the teammate rewrote, is left alone. It is reversible, `ask_owner: false`, and has `starter` and `already` test cases.

Migration 01 is #13099 (merged).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/starter-agent/test/template.test.ts`
- `packages/teammate/.migrations/02/test/already/after/test/template.test.ts`
- `packages/teammate/.migrations/02/test/already/before/test/template.test.ts`
- `packages/teammate/.migrations/02/test/starter/after/test/template.test.ts`
- `packages/teammate/.migrations/02/test/starter/before/test/template.test.ts`

## Prior art

_not recorded_

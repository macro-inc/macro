---
pr: 12015
title: "fix(sdk): let programs import entity handle types from the root"
date: 2026-11-26
area: "sdk"
crates:
  - "code_execution"
  - "sdk"
paths:
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/macro.ts"
  - "packages/sdk/tests/root-exports.test.ts"
severity: user-facing
source: backfilled
---

# fix(sdk): let programs import entity handle types from the root

[#12015](https://github.com/macro-inc/macro/pull/12015), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

Agent programs in code mode name the SDK's handles in their own helpers, as they would with any package: `import type { Channel } from '@macro-inc/sdk'` and then `const work = async (c: Channel) => …`. The core handle classes (`Channel`, `Message`, `Project`, `Document`, `Task`, `EmailThread`, `EmailMessage`, …) are not exported from the SDK root, so the type check rejects the program with TS2305. Since the import fails, the missing type turns into `unknown`, and that usually adds a few TS18046/TS7006 errors after it. The model then spends a turn rewriting the program with `ReturnType<typeof macro.channels.byId>`.

Across all users over the last 7 days, about 32 type-check rejections in about 28 sessions came from importing an entity handle from the root: `Project` 13, `Message` 5, `Document` 4, `Comment` 4, `Task` 3, `EmailMessage`, `EmailThread` and `Channel` 2 each, and `AgentSession` 1. Each one cost a repair turn. The figures come from the read replica and count rejection frames and symbol names only. (`CodeContext` is the same mistake and is handled separately in #11780.)

## Fix

- `packages/sdk/src/macro.ts`: export the entity handle classes that weren't exported yet, as types. That covers agent sessions, calendar, channels, chats, CRM companies and contacts, databases and their columns, rows, tables and views, comments, documents, email attachments, labels, links, messages and threads, notifications, projects, property definitions and options, routine runs and templates, tasks, teams, users and webhooks. They are type-only, so the runtime exports don't change and a handle still comes from its namespace. The declarations programs are checked against already mention every one of these classes as a return type, so this adds names, not new API.
- `crates/code_execution/src/outbound/deno/test.rs`: a Deno type-check test runs a program that imports ten handles with `import type` and again with a plain `import`, and checks that an imported `Channel` is the class, not `any`.
- `packages/sdk/src/macro.ts` also exports the ten handles the first pass missed: `Thread`, `ForeignEntity`, `DiscussionComment`, `AccountManagerGrant`, `SystemSkill`, `QueuedAction`, `DatabaseWebhook`, `WorkspaceQuery`, `CalendarReplacement` and `ImportEntry`.
- `packages/sdk/tests/root-exports.test.ts`: every `export class` under `src/entities`, namespaces aside, must be exported from the root (read with the TypeScript checker). Before those ten exports it fails listing exactly them.
- `packages/sdk/AGENTS.md`: export every handle class, at least as a type. The guide names the new test.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/tests/root-exports.test.ts`

## Prior art

_not recorded_

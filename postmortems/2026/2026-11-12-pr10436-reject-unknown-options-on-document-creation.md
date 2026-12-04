---
pr: 10436
title: "fix(sdk): reject unknown options on document creation"
date: 2026-11-12
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/documents/create.test.ts"
  - "packages/sdk/src/entities/documents/document.ts"
  - "packages/sdk/src/entities/documents/namespace.ts"
  - "packages/sdk/src/utils/options.ts"
severity: user-facing
source: backfilled
---

# fix(sdk): reject unknown options on document creation

[#10436](https://github.com/macro-inc/macro/pull/10436), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Code-mode programs call the SDK as plain JavaScript, with no type check. A program that called `macro.documents.create({ name, content })` had `content` dropped silently: the document was created empty while the agent reported it had written the content. `content` is the option name of `documents.upload`, so the mix-up is easy to make.

## Fix

- A small `rejectUnknownOptions` helper (`src/utils/options.ts`) throws a `MacroError` naming the unknown keys and the accepted ones, e.g. ``documents.create does not take `content`; its options are `name`, `markdown`, `project`.``
- The documents create family calls it: `create`, `createSnippet`, `createSkill` (in the public `Document` statics, so both entry points are covered), `createCanvas`, `createSpreadsheet`, `upload` and `createUpload`. A rejected call is a rejected promise.
- The accepted keys are a map typed `Record<keyof Options, true>`, so a map that misses an option of the method's type fails to compile.
- Tests: `documents.create` with `content` rejects and sends no request; with `markdown` it creates the document.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/src/entities/documents/create.test.ts`

## Prior art

_not recorded_

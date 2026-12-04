---
pr: 11137
title: "fix(sdk): seed list handles with the fields their listing returned"
date: 2026-11-18
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/channels/channel.ts"
  - "packages/sdk/src/entities/channels/namespace.ts"
  - "packages/sdk/src/entities/documents/document.ts"
  - "packages/sdk/src/entities/email/namespace.ts"
  - "packages/sdk/src/entities/email/thread.ts"
  - "packages/sdk/src/entities/entity.ts"
  - "packages/sdk/src/utils/lazy.ts"
  - "packages/sdk/tests/lazy.test.ts"
  - "packages/sdk/tests/seeded-handles.test.ts"
severity: user-facing
source: backfilled
---

# fix(sdk): seed list handles with the fields their listing returned

[#11137](https://github.com/macro-inc/macro/pull/11137), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

List endpoints return each item's metadata, but `channels.list()`, `documents.recent()` and `email.inbox()` built bare handles and threw it away, so an agent loop reading `name()` or `type()` made one detail request per item. Sampled agent executions made 646 and 900 serial `GET /channels/{id}` requests and both timed out at 30 s; document loops made 1,319 detail requests after `recent()`.

Before / after (`tests/seeded-handles.test.ts`, fake transport counting detail requests):

```
before: 2 pass, 5 fail
(fail) channel handles from channels.list() > read a named channel name and type without a detail request
(fail) channel handles from channels.list() > load the name the listing did not carry
(fail) channel name search hits carry their type
(fail) documents.recent() handles read listed metadata without a detail request
(fail) email.inbox() handles read preview fields without a thread request
after:  10 pass, 0 fail (with tests/lazy.test.ts)
```

## Fix

`Lazy` keeps a partial record of fields a listing returned (`know`), and `MacroEntity.field()`/`mappedField()` read a listed field before loading the detail. Null or missing listed values are never kept, so a field the listing did not carry still loads. A full load, `set()` or `clear()` (and so every `mutate()`) drops the listed fields. `toJSON()` still serializes only loaded detail, so handles serialize exactly as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/tests/lazy.test.ts`
- `packages/sdk/tests/seeded-handles.test.ts`

## Prior art

_not recorded_

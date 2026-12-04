---
pr: 12331
title: "fix(sdk): seed search hit handles with the names their hits carry"
date: 2026-12-02
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/src/entities/chats/chat.ts"
  - "packages/sdk/src/entities/documents/document.ts"
  - "packages/sdk/src/entities/projects/project.ts"
  - "packages/sdk/src/entities/tasks/task.ts"
  - "packages/sdk/tests/seeded-search-hits.test.ts"
severity: user-facing
source: enriched
---

# fix(sdk): seed search hit handles with the names their hits carry

[#12331](https://github.com/macro-inc/macro/pull/12331), merged 2026-12-02.

## Symptom

Reading names from SDK search results incurred individual detail requests, and a program could hit its deadline doing so.

## Root cause

Search constructors returned bare handles even though the hits already included names and, for documents, type and owner.

## Fix

SDK document, task, chat, and project search seed their result handles from those hit fields. Accessors can reuse the returned values without a detail fetch.

## How it was found

Agent execution traces showed extra detail reads and one deadline failure.

## Prevention

`packages/sdk/tests/seeded-search-hits.test.ts` checks seeded fields across search result types.

## Prior art

None found.

---
pr: 11841
title: "fix(ai-editing-worker): stop markdown reads and writes failing on long notes"
date: 2026-11-23
area: "ai-editing-worker"
crates:
  - "ai-editing-worker"
paths:
  - "bun.lock"
  - "services/ai-editing-worker/AGENTS.md"
  - "services/ai-editing-worker/package.json"
  - "services/ai-editing-worker/src/endpoints/markdown.ts"
  - "services/ai-editing-worker/src/markdown/body.test.ts"
  - "services/ai-editing-worker/src/markdown/body.ts"
  - "services/ai-editing-worker/src/spreadsheet/runtime.test.ts"
  - "services/ai-editing-worker/src/sync-document.ts"
severity: user-facing
source: enriched
---

# fix(ai-editing-worker): stop markdown reads and writes failing on long notes

[#11841](https://github.com/macro-inc/macro/pull/11841), merged 2026-11-23.

## Symptom

SDK Markdown reads or writes could repeatedly return 502 for long-lived or long documents.

## Root cause

The worker fetched complete snapshots with history, hitting the sync snapshot limit. Oversized LCS tables fell back to replacing the entire changed span, which could exceed the update operation limit.

## Fix

`sync-document.ts` requests shallow state. `markdown/body.ts` uses a bounded Myers diff for spans above the LCS limit, and the endpoint reports oversized writes as writes.

## How it was found

Service errors showed HTTP 413 from sync underneath the failing Markdown endpoint.

## Prevention

`services/ai-editing-worker/src/markdown/body.test.ts` adds a distant-edit regression for a large document.

## Prior art

None found.

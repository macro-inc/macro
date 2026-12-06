---
pr: 12276
title: "fix(desktop): serve SoupPreviewPage reads in the native E2E fixture"
date: 2026-11-26
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/fixtures/server.test.ts"
  - "apps/web/tests/native/fixtures/server.ts"
severity: internal
source: enriched
---

# fix(desktop): serve SoupPreviewPage reads in the native E2E fixture

[#12276](https://github.com/macro-inc/macro/pull/12276), merged 2026-11-26.

## Symptom

Linux native end-to-end smoke and full tests failed when preview lists requested `SoupPreviewPage`.

## Root cause

The fixture server did not implement the GraphQL operation used for one-shot previews.

## Fix

`apps/web/tests/native/fixtures/server.ts` returns an empty preview page for the fixture user. It rejects Mail views on that operation.

## How it was found

The smoke test logged 13 `Unimplemented Soup operation: SoupPreviewPage` responses.

## Prevention

`apps/web/tests/native/fixtures/server.test.ts` checks empty preview lists and Mail refusal.

## Prior art

None found.

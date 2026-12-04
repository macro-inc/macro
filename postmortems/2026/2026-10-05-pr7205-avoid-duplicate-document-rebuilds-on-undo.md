---
pr: 7205
title: "fix(editor): avoid duplicate document rebuilds on undo"
date: 2026-10-05
area: "editor"
crates:
  - "loro-mirror"
paths:
  - "docs/AGENT_GUIDE/documents.md"
  - "packages/loro-mirror/src/core/mirror.ts"
  - "packages/loro-mirror/tests/core/mirror-notifications.test.ts"
severity: user-facing
source: enriched
---

# fix(editor): avoid duplicate document rebuilds on undo

[#7205](https://github.com/macro-inc/macro/pull/7205), merged 2026-10-05.

## Symptom

Bulk document undo triggered thousands of Loro Mirror notifications and took seconds in
a 1,000-node benchmark.

## Root cause

The mirror subscribed to nested containers as well as the document. Both subscriptions
rebuilt and notified for changes already handled by the document batch.

## Fix

`packages/loro-mirror/src/core/mirror.ts` removes nested container subscriptions and
their handler. The document subscription rebuilds and notifies once for each batch.

## How it was found

A mirror-only benchmark counted 2,002 notifications during undo of 1,000 nodes.

## Prevention

`packages/loro-mirror/tests/core/mirror-notifications.test.ts` covers one rebuild for
bulk local edits, undo, redo, and remote imports.

## Prior art

None found.

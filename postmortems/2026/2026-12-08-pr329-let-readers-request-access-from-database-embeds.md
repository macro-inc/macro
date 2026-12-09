---
pr: 329
title: "fix(databases): let readers request access from database embeds"
date: 2026-12-08
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/access-requests/access-requests.tsx"
  - "apps/web/src/features/access-requests/queries/source.ts"
  - "apps/web/src/features/block-database/component/DatabaseCardSkeleton.tsx"
  - "apps/web/src/features/block-database/component/DatabaseEmbedAccess.tsx"
  - "apps/web/src/features/block-database/document-database.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/queries/access-requests/requests.ts"
  - "apps/web/tests/ui/database/embed.html"
  - "apps/web/tests/ui/database/embed.tsx"
  - "apps/web/tests/ui/database/playwright.config.ts"
  - "apps/web/tests/ui/database/toolbar.browser.e2e.ts"
  - "apps/web/tests/ui/database/vite.config.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: written
---

# fix(databases): let readers request access from database embeds

[PR #329](https://github.com/macro-inc/macro-internal/pull/329)

## Symptom

A database embedded in a shared document could show an empty-looking area or a generic retry after access was refused. Its header or compact reference could display a title stored in the document.

## Root cause

The editor rendered database detail independently of the sharing flow. It handled permission failures as generic load errors and used the serialized title while live metadata was unavailable.

## Fix

An authenticated reader can request View access from the expanded card after a permission refusal and a fresh access-state read. The card confirms a submitted request from the server acknowledgement and reads it back on reload. The embed and chip use generic labels until database detail succeeds.

## How it was found

A shared document containing a database with separate permissions exposed the problem. Tracing the document decorator through the database detail and sharing routes identified the missing connection.

## Prevention

Chromium regression tests cover successful detail, both refusal status codes, submit and reconciliation failures, pending state after reload, and reopening database detail after a grant.

## Prior art

- Wait for a fresh access-request state before offering a request for a denied item. [#9193](https://github.com/macro-inc/macro/pull/9193)
- Reuse the database detail and sharing queries so observers share their reads. [#10014](https://github.com/macro-inc/macro/pull/10014)

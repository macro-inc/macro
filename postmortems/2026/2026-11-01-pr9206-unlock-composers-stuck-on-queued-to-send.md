---
pr: 9206
title: "fix(email): unlock composers stuck on \"Queued to send\""
date: 2026-11-01
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/SessionExpiredRedirect.tsx"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/outbox-session.test.ts"
  - "apps/web/src/lib/queries/email/outbox-session.ts"
  - "apps/web/src/routes/BasePath.test.tsx"
  - "docs/agent-guide/login.md"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(email): unlock composers stuck on "Queued to send"

[#9206](https://github.com/macro-inc/macro/pull/9206), merged 2026-11-01.

## Symptom

An email composer could stay disabled with a queued-send message even though no send was queued.

## Root cause

Unavailable local draft storage was treated as a possible queued send. An old account could retain ownership of the storage epoch, and an expired or signed-out page could keep its retired session.

## Fix

A confirmed account can take over draft storage with a new epoch, clearing the old working copies while preserving approved sends. Session expiry and externally retired sessions reload the page so draft storage can reopen.

## How it was found

Browser logs showed draft-session failures across web, desktop, and mobile.

## Prevention

`apps/web/src/lib/queries/email/local-draft-store.test.ts`, `local-drafts.test.ts`, and `outbox-session.test.ts` cover account takeover and session retirement.

## Prior art

- [#8386](https://github.com/macro-inc/macro/pull/8386): made unavailable draft storage gate edits when a send might be queued.

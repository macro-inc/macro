---
pr: 13074
title: "fix(email): keep a restored email listed after Undo when the Trash is confirmed first"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/email-mailbox-state.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/tests/email-e2e/organise-state.spec.ts"
severity: user-facing
source: enriched
---

# fix(email): keep a restored email listed after Undo when the Trash is confirmed first

[#13074](https://github.com/macro-inc/macro/pull/13074), merged 2026-12-02.

## Symptom

Undo after trashing a thread could briefly restore it, then let it vanish again until the restore response arrived.

## Root cause

The optimistic restore predicted empty inbox sort time or a projection capsule without an outbound time. Mail treated those values as cleared sort facts and dropped the row once the old server page no longer carried it.

## Fix

`mailbox-state.ts` omits empty sort values from the thread prediction. The restore fragment in `email-mailbox-state.graphql` includes the outbound timestamp so Sent membership can be preserved when it exists.

## How it was found

Development observations showed the row disappearing after a fresh Trash read and returning two to five seconds later with the restore.

## Prevention

`mailbox-state.test.ts` and `apps/web/tests/email-e2e/organise-state.spec.ts` cover the restore prediction and retained rows in Mail.

## Prior art

- [#13026](https://github.com/macro-inc/macro/pull/13026): Added optimistic restore after Trash Undo.

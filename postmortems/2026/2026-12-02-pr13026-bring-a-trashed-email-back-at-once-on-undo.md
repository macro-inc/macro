---
pr: 13026
title: "fix(email): bring a trashed email back at once on Undo"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/trash-emails.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-mailbox-effects-exchange.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/email-mailbox-state.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/tests/email-e2e/organise-state.spec.ts"
severity: user-facing
source: enriched
---

# fix(email): bring a trashed email back at once on Undo

[#13026](https://github.com/macro-inc/macro/pull/13026), merged 2026-12-02.

## Symptom

Undoing Trash could take several seconds before the email reappeared.

## Root cause

Undo waited for the trash response, and the restore lacked an optimistic projection after Trash cleared the thread's list fields.

## Fix

Capture the pre-trash fields in `setEmailMailboxFolderStates` and use them to predict the restored list row. Queue Undo behind the admitted Trash and reconcile eventual refusals.

## How it was found

A development reproduction took about four seconds to show the thread again.

## Prevention

Updated `trash-emails.test.ts`, `mailbox-state.test.ts`, and `tests/email-e2e/organise-state.spec.ts`.

## Prior art

None found.

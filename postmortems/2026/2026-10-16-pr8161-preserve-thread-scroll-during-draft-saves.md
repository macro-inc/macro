---
pr: 8161
title: "fix(email): preserve thread scroll during draft saves"
date: 2026-10-16
area: "email"
crates:
  - "email_utils"
  - "web"
  - "workspace-hack"
paths:
  - "Cargo.lock"
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/email/draft-cache.test.ts"
  - "apps/web/src/lib/queries/email/draft-cache.ts"
  - "apps/web/src/lib/queries/email/draft-queue.test.ts"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/draft.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.test.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.ts"
  - "apps/web/src/lib/queries/email/write-completion.test.tsx"
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/Cargo.toml"
  - "crates/email_utils/src/body_replyless/test.rs"
  - "crates/workspace-hack/Cargo.toml"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): preserve thread scroll during draft saves

[#8161](https://github.com/macro-inc/macro/pull/8161), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

Saving an email draft could force the open thread to scroll. Reply extraction
serialized HTML attributes in nondeterministic order, making unchanged message
bodies appear different, while draft saves also triggered redundant thread reads.

## Fix

- Enable deterministic attribute serialization in `email_utils` and update the
  generated dependency metadata.
- Evict inactive legacy message caches when a save completes, including after
  thread cleanup. Defer active cache eviction until thread exit so reopening
  loads the saved draft without disturbing the active thread.
- Skip GraphQL thread revalidation when the save response already patches its
  messages; retain reconciliation for missing snapshots and inbox moves.
- Add regression coverage and update the email autosave guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/draft-cache.test.ts`
- `apps/web/src/lib/queries/email/draft-queue.test.ts`
- `apps/web/src/lib/queries/email/graphql/draft.test.ts`
- `apps/web/src/lib/queries/email/write-completion.test.tsx`

## Prior art

_not recorded_

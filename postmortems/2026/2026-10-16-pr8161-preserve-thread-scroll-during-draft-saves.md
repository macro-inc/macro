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
source: enriched
---

# fix(email): preserve thread scroll during draft saves

[#8161](https://github.com/macro-inc/macro/pull/8161), merged 2026-10-16.

## Symptom

Autosaving an email draft could force the open thread to scroll.

## Root cause

Reply extraction serialized unchanged HTML attributes in varying order, and autosave triggered redundant reads of the active thread.

## Fix

`email_utils` emits attributes deterministically. `draft-cache.ts` evicts inactive legacy messages and defers active eviction until thread exit, while GraphQL skips revalidation when the save already patches the thread.

## How it was found

_not recorded_

## Prevention

`body_replyless/test.rs`, `draft-cache.test.ts`, `draft-queue.test.ts`, `graphql/draft.test.ts`, and `write-completion.test.tsx` cover serialization and draft-save cache behavior.

## Prior art

None found.

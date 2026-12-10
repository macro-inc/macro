---
pr: 474
title: "fix(email): match recipient address local part in universal input"
date: 2026-12-09
area: "email"
crates:
  - "web"
  - "cache_core"
  - "cache_turso"
  - "graphql_cache_plugin"
paths:
  - "apps/web/src/features/universal-input/actions.test.ts"
  - "apps/web/src/features/universal-input/actions.ts"
  - "apps/web/src/features/universal-input/core/recipient-references.test.ts"
  - "apps/web/src/features/universal-input/core/recipients.ts"
  - "apps/web/src/features/universal-input/queries/composer-recipients.test.ts"
  - "apps/web/src/features/universal-input/queries/composer-recipients.ts"
  - "apps/web/src/features/universal-input/queries/input-people.test.ts"
  - "apps/web/src/features/universal-input/queries/input-people.ts"
  - "apps/web/src/features/universal-input/views/email-draft.tsx"
  - "apps/web/src/lib/graphql-cache/people/generated.ts"
  - "apps/web/src/lib/queries/contacts/host-policy.ts"
  - "apps/web/src/lib/queries/contacts/reference-query.ts"
  - "apps/web/src/lib/queries/contacts/references.test.ts"
  - "apps/web/src/lib/queries/contacts/references.ts"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test/people.rs"
  - "crates/local_cache/cache_core/src/people.rs"
  - "crates/local_cache/cache_core/src/people/references.rs"
  - "crates/local_cache/cache_core/src/people/references/test.rs"
  - "crates/local_cache/cache_core/src/people/schema.json"
  - "crates/local_cache/cache_turso/tests/common/people.rs"
severity: user-facing
source: written
---

# fix(email): match recipient address local part in universal input

[#474](https://github.com/macro-inc/macro-internal/pull/474).

## Symptom

Drafting an email in Universal Input using the local part of a known recipient's email address (before `@`) left that token as an unresolved chip whenever the contact's display name differed, even though the composer's To suggestions matched the same handle.

## Root cause

Universal Input's email picker switched to email-profile suggestions with `matchLocalPart: true`, but automatic recipient resolution (`useInputPeople` -> `resolveContactReferences` -> `resolveRecipients`) still only matched full display names, first names, full email addresses, and canonical user IDs. Neither `cache_core::people::references::ReferenceCollector`, the server reference fallback, nor `resolveRecipientTerms` checked the address local part.

## Fix

Added an optional `match_local_part` flag on `PeopleReferenceRequest` (reference policy version 5, omitted when `false` for policy-4 host compatibility), gated native calls on a zero-label policy probe with bounded directory-page server fallback, and added opt-in `matchLocalPart` matching at the exact tier in `resolveRecipientTerms` and `composerRecipients`. Enabled `matchLocalPart` only for Universal Input email drafts (`to`, `cc`, `bcc`), preserving two-witness ambiguity checks and leaving message, calendar, and search resolution unchanged.

## How it was found

Manual verification of email recipient ranking in Universal Input on dev.

## Prevention

Added unit tests covering exact local-part resolution, exact-over-first-name precedence, duplicate/name-collision ambiguity, policy-4 host compatibility fallback, and email-only opt-in (`crates/local_cache/cache_core/src/people/references/test.rs`, `apps/web/src/lib/queries/contacts/references.test.ts`, `apps/web/src/features/universal-input/core/recipient-references.test.ts`, `apps/web/src/features/universal-input/queries/composer-recipients.test.ts`, `apps/web/src/features/universal-input/queries/input-people.test.ts`, and `apps/web/src/features/universal-input/actions.test.ts`).

## Prior art

- [#250](https://github.com/macro-inc/macro-internal/pull/250) (`postmortems/2026/2026-12-08-pr250-rank-composer-recipients-by-frecency-and-local-part.md`): added `matchLocalPart: true` to email recipient suggestions in compose, reply, and Universal Input pickers, but did not update `resolveReferences` or `resolveRecipients`.
- [macro-inc/macro#12881](https://github.com/macro-inc/macro/pull/12881) (`postmortems/2026/2026-12-02-pr12881-hold-cmd-k-s-search-for-a-person-it-can-t-identify.md`): established that Universal Input must keep ambiguous or unverified person terms unresolved rather than guessing.

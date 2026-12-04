---
pr: 11227
title: "fix(contacts): keep a mention's person listed while its read starts"
date: 2026-11-18
area: "contacts"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/context/quickAccess/person-list.test.tsx"
  - "apps/web/src/lib/queries/contacts/directory-query.ts"
severity: user-facing
source: enriched
---

# fix(contacts): keep a mention's person listed while its read starts

[#11227](https://github.com/macro-inc/macro/pull/11227), merged 2026-11-18.

## Symptom

A matching person could briefly disappear from a mention menu. Pressing Enter during the gap could close the menu without adding the person to Cc.

## Root cause

The contact query was pending but had not started fetching its new key after debounce. `loading()` was false, so the person list dropped its retained matches.

## Fix

`contacts/directory-query.ts` tracks who the settled query should read for and keeps the window pending through the handoff. Matching entries stay available while the next read is pending.

## How it was found

The reply-to-Cc browser test intermittently failed, and the PR body records the brief empty menu interval.

## Prevention

`person-list.test.tsx` covers preserving matching rows across the pending query transition.

## Prior art

None found.

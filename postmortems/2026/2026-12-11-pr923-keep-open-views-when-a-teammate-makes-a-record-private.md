---
pr: 923
title: "fix(crm): keep open views when a teammate makes a record private"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/crm-cache-scope.ts"
  - "apps/web/src/lib/queries/persistence.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-cache.ts"
  - "docs/architecture/graphql-cache.md"
severity: user-facing
source: written
---

# fix(crm): keep open views when a teammate makes a record private

[#923](https://github.com/macro-inc/macro-internal/pull/923).

## Symptom

When a teammate made a CRM record private, every open tab of everyone else on the team flashed to a loading skeleton for about 200 ms and remounted every view, losing unsaved drafts, scroll and other in-memory state, in whatever part of the app they were working.

## Root cause

A teammate's change raises the team's visibility revision, and each member's cache retires with the `permission` scope so records now hidden from them go. That scope's predicate, `retiredByCrmDenial`, retired every query but the owner's privacy controls, including the signed-in user's identity. With the identity pending, `UserContext` reported the person as not yet known, and `withAuth` swapped every signed-in route for its skeleton until the identity was read again, disposing the views underneath.

## Fix

The `permission` predicate keeps the identity: the account is the same, the identity holds no CRM data, and the retirement's refetch still reads it again in place. Persistence already exempted it the same way while CRM access is denied. An account change still retires through its own scope, which clears everything, identity included; sign-out still clears all persistence; an expired session still signs out.

## How it was found

A trace of a teammate's tab while one member made a record private, during the private CRM records rollout.

## Prevention

`persistence.test.ts` retires with the CRM denial predicate and checks that the identity stays ready through the retirement and its refetch, is read again, and stays on disk while the hidden record goes; an account retirement still clears it from memory and disk. It fails without the change.

## Prior art

- [#14001](https://github.com/macro-inc/macro/pull/14001): a lost cache transport looked like a policy change, so permission retirement cleared user info and remounted every view; that fix kept the authority through transport recovery but left the predicate retiring the identity, which a real visibility change still reached.
- [#10848](https://github.com/macro-inc/macro/pull/10848): introduced the CRM access cache and the `permission` retirement this changes.

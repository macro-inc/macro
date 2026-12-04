---
pr: 642
title: "fix(email): Recipient selector losing focus on mount"
date: 2025-12-15
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/core/email-link/index.ts"
  - "js/app/packages/core/util/createControlledOpenSignal.ts"
severity: user-facing
source: enriched
---

# fix(email): Recipient selector losing focus on mount

[#642](https://github.com/macro-inc/macro/pull/642), merged 2025-12-15.

## Symptom

Opening the email composer from the unified list briefly focused the recipient selector, then moved focus away.

## Root cause

`useEmailLinks` read query data in a memo, triggering Suspense. Closing the create menu through `createControlledOpenSignal` tried to restore focus to the previous view.

## Fix

`useEmailLinks` reads the query on demand through `isConnected`. `Launcher.tsx` suppresses focus restoration when opening another view.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#221](https://github.com/macro-inc/macro/pull/221): addressed focus restoration in the same helper.

---
pr: 2334
title: "fix(email): use soup mark-done for 'e' key instead of email archive"
date: 2026-04-01
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/util/emailHotkeys.ts"
severity: user-facing
source: enriched
---

# fix(email): use soup mark-done for 'e' key instead of email archive

[#2334](https://github.com/macro-inc/macro/pull/2334), merged 2026-04-01.

## Symptom

Pressing E in an email thread archived or unarchived it through an email-specific shortcut, bypassing Soup's mark-done navigation.

## Root cause

`registerEmailHotkeys` in `emailHotkeys.ts` registered E to call `archiveThread`.

## Fix

`emailHotkeys.ts` drops that registration and `Email.tsx` removes its handler arguments. The Soup mark-done action handles E, archives the email, and advances selection.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1802](https://github.com/macro-inc/macro/pull/1802): Made marking an email done archive it.
- [#1774](https://github.com/macro-inc/macro/pull/1774): Updated list navigation after marking emails done.

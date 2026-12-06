---
pr: 14210
title: "fix(email): drive the IMAP address step in the connection lifetime test"
date: 2026-12-06
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailEmptyState.connect.test.tsx"
severity: ci
source: written
---

# fix(email): drive the IMAP address step in the connection lifetime test

[#14210](https://github.com/macro-inc/macro/pull/14210).

## Symptom

Main Tests failed two cases in `EmailEmptyState.connect.test.tsx`: the Email
and Home "keeps the IMAP form and typed credentials across loading and empty
states" tests could not find the "Password or app password" field.

## Root cause

#14190 added an address step to the IMAP connect dialog. The address is
seeded once the connected inboxes load, and the password field appears only
after Continue runs discovery. The test still expected the password field
right after choosing IMAP. PR CI skips web tests, so the break surfaced on
main.

## Fix

The test confirms the seeded address, clicks Continue, waits for the password
field and checks discovery ran for that address, then asserts as before that
typed credentials survive the loading and empty states.

## How it was found

The Main Tests run on main.

## Prevention

None added. Web unit tests run only on main; running the touched feature's
tests locally before pushing (as `ImapConnectDialog.test.tsx` was updated in
#14190) would have caught it.

## Prior art

None found in `postmortems/` for this test; #14190 updated the dialog's own
tests for the same step.

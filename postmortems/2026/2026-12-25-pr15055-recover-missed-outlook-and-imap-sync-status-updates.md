---
pr: 15055
title: "fix(email): recover missed Outlook and IMAP sync status updates"
date: 2026-12-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/auth/account-scope.test.tsx"
  - "apps/web/src/lib/queries/email/link.ts"
severity: user-facing
source: written
---

# fix(email): recover missed Outlook and IMAP sync status updates

[#15055](https://github.com/macro-inc/macro/pull/15055).

## Symptom

An empty mailbox or Email settings could keep showing “Syncing” in a focused
tab after the server had finished the import or required a reconnect.

## Root cause

Outlook and IMAP folder imports have no intermediate thread counts. Missing
the terminal event left the links query without a scheduled read. Stale time
alone does not start a new request, and the recovery timer only ran for
pending inbox removals.

## Fix

Reuse the links query's 30-second recovery interval while an owned Outlook or
IMAP inbox is syncing. The next settled response stops the timer unless
another import or removal is pending. This does not restart a mailbox job.

## How it was found

A query observer kept its initial status when the next server response was
ready but no gateway update or focus change arrived.

## Prevention

The account scope tests advance the clock without an event, verify completion
and reconnect states, then check that further time causes no more reads.

## Prior art

- [#13798](https://github.com/macro-inc/macro/pull/13798) recovered missed disconnect events on the same links query.
- [#12749](https://github.com/macro-inc/macro/pull/12749) refreshed mail lists after reconnect.
- [#4263](https://github.com/macro-inc/macro/pull/4263) added counted progress for Gmail.
- [#12061](https://github.com/macro-inc/macro/pull/12061) prioritised Outlook inbox import.
- [#12843](https://github.com/macro-inc/macro/pull/12843) separated new mail visibility from queued import work.

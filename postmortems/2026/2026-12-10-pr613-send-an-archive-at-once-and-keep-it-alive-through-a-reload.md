---
pr: 613
title: "fix(crm): send an archive at once and keep it alive through a reload"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/ConfirmDialog.test.tsx"
  - "apps/web/src/components/ui/components/ConfirmDialog.tsx"
  - "apps/web/src/features/crm/components/record-visibility-action.tsx"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/company-visibility.test.ts"
  - "apps/web/src/features/routines/queries/routine-draft.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-email-privacy.test.ts"
  - "apps/web/tests/functional/crm-record-unavailable.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr613-send-an-archive-at-once-and-keep-it-alive-through-a-reload.md"
severity: user-facing
source: written
---

# fix(crm): send an archive at once and keep it alive through a reload

[#613](https://github.com/macro-inc/macro-internal/pull/613).

## Symptom

After confirming Archive on a company or person, nothing showed the archive was in progress, and the page turned Archived 10–13 s later on dev. Reloading or leaving the page in that window usually lost the archive: the record stayed active.

## Root cause

The company archive awaited a full re-read of the company, to learn which contacts the archive would cascade to, before it sent the write, so a reload during that read meant the write was never sent. The write itself was an ordinary request, which the browser cancels when the page unloads, and the server drops a request whose client has gone before it commits. On desktop the confirmation only disabled its buttons while pending, and the Archive button showed nothing, so the wait looked like nothing was happening. The 10–13 s was dev-wide slowness in that window (the CRM authorization queries every request runs were 20–100× their usual time), not the archive path.

## Fix

Archive and restore requests are sent with `keepalive`, so the browser finishes them after the page goes away, and the company archive reads its roster alongside the write instead of before it. A failed roster read is tried once more after the write; if it still fails, the people already cached for the company stand in and the error is reported, since the contact lists are re-read and realtime updates cover the cascaded contacts. The desktop confirmation and the record's Archive or Restore button show a spinner until the server answers.

## How it was found

Reported from a dev walk of the CRM. Dev traces showed the read-then-write order and its timings, and request metrics showed a person archive PUT that ended with no status code when its page reloaded. A local browser probe confirmed that a preflighted cross-origin PUT survives a reload with `keepalive` and is cancelled without it.

## Prevention

Unit tests check that the company write goes out before the roster read answers, that a failed roster read is retried, that a confirmed archive still shows with the cached people when the roster cannot be read, that both visibility requests use `keepalive`, and that the desktop confirmation marks its pending choice busy. The functional `crm-record-unavailable` spec holds the write and checks Archive and Restore stay visibly in progress on desktop and phone until it is answered. All fail without the fix.

## Prior art

- #13703 (fix(crm): keep focus on the record after Archive or Restore): its disabled-while-saving focus handling still holds with the spinner; the new spec checks focus lands on Restore.
- #13958 (fix(crm): resume email sync when restoring a company): the previous change to this mutation.
- No earlier fix of a write lost on page reload; `service-call/client.ts` already used `keepalive` for leaving a call, without a postmortem.

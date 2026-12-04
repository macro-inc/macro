---
pr: 9206
title: "fix(email): unlock composers stuck on \"Queued to send\""
date: 2026-11-01
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/SessionExpiredRedirect.tsx"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/outbox-session.test.ts"
  - "apps/web/src/lib/queries/email/outbox-session.ts"
  - "apps/web/src/routes/BasePath.test.tsx"
  - "docs/agent-guide/login.md"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email): unlock composers stuck on "Queued to send"

[#9206](https://github.com/macro-inc/macro/pull/9206), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

Email composers could get stuck disabled with nothing queued. Send was greyed out with the tooltip "Queued to send. Cancel the send before editing.", the fields took no input, keystrokes fell through to list hotkeys (archive), and on one path a reload did not help.

Since #8386, the composer treats unreadable draft storage as "a send may be queued". Draft storage refused to open in two situations:

- **A second account signed in on a device without the first signing out.** Only sign-out rotates the draft-storage epoch, so the previous account still owned it. The store then fenced the new account on every page load, permanently.
- **A page's draft session ended outside it.** Two ways:
  - Session expiry clears local auth and then navigates within the same page, so signing back in there kept the cleared session.
  - Another tab signed out.

  Storage never reopens in such a page, and nothing reloaded it.

Browser logs show about 50 users hit one of these between Oct 24 and Oct 30, across web, desktop, iOS and Android.

## Fix

```
fresh page, account A confirmed by the server
  └─ activate(A, E) finds storage owned by B at epoch E (B never signed out)
       └─ take over as B's sign-out would have:
          retire E, start E', clear B's working copies, keep approved sends,
          discard draft saves B queued before the takeover
       └─ localStorage epoch := E', unless a sign-out moved it meanwhile

page whose session ended outside it
  (storage event, restore from the back/forward cache, or the account changed)
  └─ flush persisted identity ─▶ reload

confirmed session expiry ─▶ clear local auth ─▶ load /welcome as a new page
                                                (native: navigate, then reload)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/local-draft-store.test.ts`
- `apps/web/src/lib/queries/email/local-drafts.test.ts`
- `apps/web/src/lib/queries/email/outbox-session.test.ts`
- `apps/web/src/routes/BasePath.test.tsx`

## Prior art

_not recorded_

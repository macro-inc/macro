---
pr: 8967
title: "fix(email): stop showing aliases as inboxes and report every inbox connection outcome"
date: 2026-10-30
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/EmailAuth.test.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/email-compose/browser-test/sender-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/sender.browser.e2e.ts"
  - "apps/web/src/features/email-compose/browser-test/ui-shim.ts"
  - "apps/web/src/features/email-view/components/EmailInboxSelector.tsx"
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/core/email-link/link-outcome.ts"
  - "apps/web/src/lib/core/email-link/native-link.test.ts"
  - "apps/web/src/lib/core/email-link/return-layout.test.ts"
  - "apps/web/src/lib/core/email-link/return-layout.ts"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/login.md"
severity: user-facing
source: backfilled
---

# fix(email): stop showing aliases as inboxes and report every inbox connection outcome

[#8967](https://github.com/macro-inc/macro/pull/8967), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Two inbox-list problems from a user request.

**1. An address the user never connected appears as an inbox.** The inbox selector showed an external address (an account at another mail provider), slightly indented with its own avatar, between the user's two real inboxes. It is a verified Gmail send-as alias. Gmail adds these by itself when a user turns on Gmailify or "Check mail from other accounts", and `users.settings.sendAs` returns it with `verificationStatus: accepted` (`crates/email/src/outbound/gmail_sender_provider.rs`). `MailAccounts` exposes it as `sendAs`, and `fromInboxOptions` flattens each inbox's aliases into the inbox selector. Those rows got a letter avatar from the alias address, and they counted toward "multiple inboxes": one inbox with one alias got an `All inboxes` row, header picker, and mobile drawer section.

**2. "Connect another account" silently did nothing (repeated attempts, no error, no backend error logs).** For a multi-inbox add, the auth-service Google callback stores the address from Google's ID token on the pending link (`linked_email`), then `/email/init?link_id=…` resolves it. If that address already has an inbox for the caller, init returns **200 with the existing inbox id**. This happens through the same-user "permission upgrade" path (logged at info) or through an existing delegation edge. It can happen when Google's chooser returns an account that is already connected, or when the address the user meant is a secondary domain of a Google Workspace user whose primary address is already connected. The client ignored the returned id and showed "Account connected", so nothing visibly changed. The analytics event even documented this: "`connected` covers re-linking an inbox that was already connected; the client cannot tell them apart." Two other outcomes were silent too: consent cancelled (`email_link_error=cancelled`, logged at info) and the `ALREADY_INITIALIZED` init answer on the native and web callbacks.

## Fix

```
plain add (mailbox consent, no reconnect target / login hint)
  start:    snapshot connected inbox ids + addresses + provider
            (loading the inbox list first if it has not loaded)
            web/desktop → return stash (sessionStorage, keyed by attempt)
            native      → in memory
  callback: init → 200 { link_id }
            link_id ∈ snapshot → alert "<address> is already connected"
                                 + "choose a different account in Google’s account chooser"
            otherwise          → "Account connected"
```

Reconnects, account hints, and calendar consent can target an existing inbox on purpose, so they take no snapshot and still report "Account connected". The backend already returns `link_id`, so no API change is needed. The client now types the response with the generated `InitResponse`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/EmailAuth.test.tsx`
- `apps/web/src/features/email-compose/browser-test/sender-fixture.tsx`
- `apps/web/src/features/email-compose/browser-test/sender.browser.e2e.ts`
- `apps/web/src/features/email-compose/browser-test/ui-shim.ts`
- `apps/web/src/lib/core/email-link/native-link.test.ts`
- `apps/web/src/lib/core/email-link/return-layout.test.ts`

## Prior art

_not recorded_

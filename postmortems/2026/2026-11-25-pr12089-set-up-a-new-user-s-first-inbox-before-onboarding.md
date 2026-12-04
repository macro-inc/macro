---
pr: 12089
title: "fix(onboarding): set up a new user's first inbox before onboarding"
date: 2026-11-25
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/FirstRunEmailSync.tsx"
  - "apps/web/src/components/app/FirstRunSetup.test.ts"
  - "apps/web/src/components/app/FirstRunSetup.ts"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/tests/email-e2e/link-first-inbox.spec.ts"
severity: user-facing
source: backfilled
---

# fix(onboarding): set up a new user's first inbox before onboarding

[#12089](https://github.com/macro-inc/macro/pull/12089), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

A first-time user who arrives in the app without going through a login screen (single sign-on that returns straight to `/app`) relies on the app chrome to set up their first inbox. The same chrome also sends first-time web users on to `/onboarding`, which renders outside the chrome.

Those were two separate effects. When the user's info arrived, the redirect could run first; its navigation runs as a router transition, and the inbox-setup effect queued behind it was disposed along with the chrome before it ran. No `POST /email/init` was sent. Phone browsers used to skip the redirect, so the setup still ran for them. Now that phone browsers take onboarding as well, the email browser suite's phone sign-up test fails on `main`. The same ordering already affected desktop browsers. Users in either case reach onboarding's email step with no inbox connected, and are asked to connect the account they just signed up with (another consent) or skip it.

## Fix

One first-run effect in the app chrome now does the work in order:

```
user info ready, onboarding not done
  ├─ agent ──────────────► /agent-setup
  └─ otherwise ──► start email sync (once per user)
                   ├─ native app ─► stay (no redirect, as before)
                   └─ web ────────► /onboarding?next=…
```

Email sync is started before the navigation, in the same effect, so nothing it depends on can be torn down first. The request itself is not tied to the chrome's lifetime once it has started.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/FirstRunSetup.test.ts`
- `apps/web/tests/email-e2e/link-first-inbox.spec.ts`

## Prior art

_not recorded_

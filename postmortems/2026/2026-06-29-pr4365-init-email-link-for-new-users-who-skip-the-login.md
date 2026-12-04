---
pr: 4365
title: "fix(email): init email link for new users who skip the login route"
date: 2026-06-29
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
severity: user-facing
source: backfilled
---

# fix(email): init email link for new users who skip the login route

[#4365](https://github.com/macro-inc/macro/pull/4365), merged 2026-06-29.

## Symptom

New signups can reach the app already authenticated without passing through a login route that inits the email link, so `POST /email/init` is never called and their inbox is never provisioned.

`initEmailLink()` (which fires `POST /email/init`) isn't a side effect of authentication — it's hand-wired into specific login UIs: the `/login` `?token=` SSO-return effect, the email-code `onComplete`, the iOS native branch, and the signup/add-inbox callbacks. A signup that arrives already authenticated on `/app` (e.g. marketing SSO setting `original_url` to the app root rather than `/login`) redirects straight to `/component/inbox` and shows the onboarding tutorial, without passing through any of those routes — so init never runs.

## Root cause

_not recorded_

## Fix

Trigger the email-link init once for first-time users from `InitialInteractiveOnboardingModal`, which already gates on the first-time-user condition (`authenticated && tutorialComplete === false`) to decide whether to show the onboarding tutorial.

- Scoped to first-time users via `tutorialComplete === false` — the same population that sees the onboarding popup — so it never fires for established users, including those who deliberately have no inbox connected.
- Uses the existing, previously-unused `initAndStartEmailSync()`.
- Fires once via a closure guard; the post-init `invalidateUserInfo()` re-runs the effect but it bails immediately, so there's no loop.
- Swallows `AlreadyInitialized` as a guard against racing a login-route init.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

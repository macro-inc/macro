---
pr: 9885
title: "fix(auth): return to invites and deep links after sign-in"
date: 2026-11-06
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/auth.tsx"
  - "apps/web/src/features/auth/core/post-auth-target.test.ts"
  - "apps/web/src/features/auth/core/post-auth-target.ts"
  - "apps/web/src/features/auth/useSsoLogin.ts"
  - "apps/web/src/features/onboarding/onboarding.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(auth): return to invites and deep links after sign-in

[#9885](https://github.com/macro-inc/macro/pull/9885), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

Team invite acceptance is low, and part of the leak is in our own flow. A signed-out invitee who opens an invite clicks **Sign In to Continue** and lands on `/login?redirect=/team-invite?id=…`, but `Login` never reads `redirect`. After sign-in or sign-up, everyone goes to Home or into generic onboarding. The invite only comes back on onboarding's team step, the seventh step.

Across five weeks of emailed invites, about 40% of invitees who opened the invite link still never joined. About a quarter of them stopped on the sign-in prompt. More than half signed up and then quit onboarding before reaching the team step that would have shown their invite. Channel invites, meeting links, and the invite-link portal use the same `?redirect=` and lose their destination the same way.

## Fix

```
before: /team-invite?id=X ─► /login?redirect=… ─► sign up ─► onboarding (8 steps) ─► Home
                                                               └─ invite shown at step 7, if reached
after:  /team-invite?id=X ─► /login?redirect=… ─► sign up ─► /team-invite?id=X ─► Accept
                                                               └─► onboarding opens already on the team
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/core/post-auth-target.test.ts`

## Prior art

_not recorded_

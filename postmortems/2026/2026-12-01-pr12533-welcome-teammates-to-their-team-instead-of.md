---
pr: 12533
title: "fix(onboarding): welcome teammates to their team instead of workspace creation"
date: 2026-12-01
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/FirstRunSetup.test.ts"
  - "apps/web/src/components/app/FirstRunSetup.ts"
  - "apps/web/src/components/app/first-run-from-invite.test.tsx"
  - "apps/web/src/features/auth/auth.tsx"
  - "apps/web/src/features/auth/components/login-card.tsx"
  - "apps/web/src/features/onboarding/browser-test/README.md"
  - "apps/web/src/features/onboarding/browser-test/fixture.tsx"
  - "apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts"
  - "apps/web/src/features/onboarding/components/macro-mark-icon.tsx"
  - "apps/web/src/features/onboarding/components/step-fallback.tsx"
  - "apps/web/src/features/onboarding/components/story-stage.tsx"
  - "apps/web/src/features/onboarding/components/workspace-intro.tsx"
  - "apps/web/src/features/onboarding/context/onboarding-context.tsx"
  - "apps/web/src/features/onboarding/core/team.test.ts"
  - "apps/web/src/features/onboarding/core/team.ts"
  - "apps/web/src/features/onboarding/create-app-onboarding-context.ts"
  - "apps/web/src/features/onboarding/queries/keys.ts"
  - "apps/web/src/features/onboarding/queries/team-membership.test.tsx"
  - "apps/web/src/features/onboarding/queries/team-membership.ts"
  - "apps/web/src/features/onboarding/tests/fake-onboarding-context.ts"
  - "apps/web/src/features/onboarding/tests/render.tsx"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.test.tsx"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.tsx"
  - "apps/web/src/features/onboarding/views/story-stage-view.tsx"
  - "apps/web/src/features/team-invitations/TeamInviteAcceptance.tsx"
  - "apps/web/src/features/team-invitations/TeamInviteLinkAcceptance.test.tsx"
  - "apps/web/src/features/team-invitations/TeamInviteLinkAcceptance.tsx"
  - "apps/web/src/features/team-invitations/invite-after-sign-in.test.tsx"
  - "apps/web/src/features/team-invitations/invite-card.tsx"
  - "apps/web/src/lib/queries/team/keys.ts"
  - "apps/web/src/lib/queries/team/own-current-team.test.tsx"
  - "apps/web/src/lib/queries/team/teams.ts"
  - "docs/agent-guide/login.md"
  - "docs/agent-guide/onboarding.md"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(onboarding): welcome teammates to their team instead of workspace creation

[#12533](https://github.com/macro-inc/macro/pull/12533), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Someone who joins an existing team (an emailed invite, an invite link, or a
domain join) still goes through a shorter onboarding: accounts, mail, calendar
and tools. Its first step said **Create your workspace** and "You'll connect
accounts and invite teammates next", which reads as starting a new team rather
than joining one.

Onboarding also read the team list from the shared query cache. That list can
predate accepting the invite, or belong to the account signed in before, so a
fix that only changed the copy could still show the creation copy to someone
who had just joined.

## Fix

```
onboarding opens ──► one team-list read in a query keyed by
                     (this onboarding entry, account, sign-in)
                     shared by the welcome step and the team step
                         │
     loading ────────────┼──► welcome step shows the loading fallback
                         │
     read ok ────────────┼──► a team someone else owns? ──► "Welcome to <team>"
                         │                         no ──► "Create your workspace"
     failed / offline ───┴──► "Welcome to Macro" (setup is never held up);
                              reads again on reconnect or Retry
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/FirstRunSetup.test.ts`
- `apps/web/src/components/app/first-run-from-invite.test.tsx`
- `apps/web/src/features/onboarding/browser-test/README.md`
- `apps/web/src/features/onboarding/browser-test/fixture.tsx`
- `apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts`
- `apps/web/src/features/onboarding/core/team.test.ts`
- `apps/web/src/features/onboarding/queries/team-membership.test.tsx`
- `apps/web/src/features/onboarding/tests/fake-onboarding-context.ts`
- `apps/web/src/features/onboarding/tests/render.tsx`
- `apps/web/src/features/onboarding/views/onboarding-flow-view.test.tsx`
- `apps/web/src/features/team-invitations/TeamInviteLinkAcceptance.test.tsx`
- `apps/web/src/features/team-invitations/invite-after-sign-in.test.tsx`
- `apps/web/src/lib/queries/team/own-current-team.test.tsx`

## Prior art

_not recorded_

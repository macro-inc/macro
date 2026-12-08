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
source: enriched
---

# fix(onboarding): welcome teammates to their team instead of workspace creation

[#12533](https://github.com/macro-inc/macro/pull/12533), merged 2026-12-01.

## Symptom

People joining an existing team could see Create your workspace during onboarding, as though they were starting a new team.

## Root cause

The welcome step used creation copy, and the shared team list cache could predate invitation acceptance or contain an earlier account's results.

## Fix

`queries/team-membership.ts` scopes the read to the onboarding entry, account, and sign-in. The welcome and team steps share it and show the joined team's name when confirmed, with a neutral fallback on read failure.

## How it was found

_not recorded_

## Prevention

The onboarding `queries/team-membership.test.tsx`, `views/onboarding-flow-view.test.tsx`, and `browser-test/onboarding.browser.e2e.ts` cover membership and copy. `apps/web/src/components/app/first-run-from-invite.test.tsx` and the team invitation tests cover invite entry.

## Prior art

None found.

---
pr: 13165
title: "fix(teams): a team is all free or all paid, and nobody on it pays for their own plan"
date: 2026-12-03
area: "teams"
crates:
  - "authentication_service"
  - "sdk"
  - "teams"
  - "web"
paths:
  - ".sqlx/query-81c199a08f16b071e239aee5799bfbac7b6b8de424dfbf5bdcffd94ba46c25ac.json"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/billing-lab/README.md"
  - "apps/web/src/features/billing-lab/core/billing-simulation.test.ts"
  - "apps/web/src/features/billing-lab/core/billing-simulation.ts"
  - "apps/web/src/features/billing-lab/create-billing-lab.test.ts"
  - "apps/web/src/features/billing-lab/create-billing-lab.ts"
  - "apps/web/src/features/billing-lab/entry.tsx"
  - "apps/web/src/features/billing-lab/queries/fixture-snapshot.ts"
  - "apps/web/src/features/billing-lab/queries/fixture-team.ts"
  - "apps/web/src/features/billing-lab/views/billing-lab.tsx"
  - "apps/web/src/features/billing-lab/views/team-previews.test.tsx"
  - "apps/web/src/features/billing-lab/views/team-previews.tsx"
  - "apps/web/src/features/onboarding/context/onboarding-context.tsx"
  - "apps/web/src/features/onboarding/create-app-onboarding-context.ts"
  - "apps/web/src/features/onboarding/primitives/team-step.ts"
  - "apps/web/src/features/onboarding/tests/fake-onboarding-context.ts"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.test.tsx"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.tsx"
  - "apps/web/src/features/paywall/PaywallComponent.tsx"
  - "apps/web/src/features/settings/Billing.tsx"
  - "apps/web/src/features/settings/Team.tsx"
  - "apps/web/src/features/settings/TeamMembers.tsx"
  - "apps/web/src/features/settings/components/billing-plan-card.test.tsx"
  - "apps/web/src/features/settings/components/billing-plan-card.tsx"
  - "apps/web/src/features/settings/components/billing-settings-view.tsx"
  - "apps/web/src/features/settings/context/billing-context.ts"
  - "apps/web/src/features/settings/core/billing-state.test.ts"
  - "apps/web/src/features/settings/core/billing-state.ts"
  - "apps/web/src/features/settings/plan-raise.tsx"
  - "apps/web/src/features/settings/views/billing-settings.test.tsx"
  - "apps/web/src/features/settings/views/billing-settings.tsx"
  - "apps/web/src/features/settings/views/team-member-menu.tsx"
  - "apps/web/src/features/team-invitations/TeamInviteAcceptance.tsx"
  - "apps/web/src/features/team-invitations/TeamInviteLinkAcceptance.test.tsx"
  - "apps/web/src/features/team-invitations/TeamInviteLinkAcceptance.tsx"
  - "apps/web/src/features/team-invitations/confirm-join-team.ts"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/plan-raise.ts"
  - "apps/web/src/lib/i18n/locales/en/team-join.ts"
  - "apps/web/src/lib/queries/auth/ai-billing.ts"
  - "apps/web/src/lib/queries/auth/index.ts"
  - "apps/web/src/lib/queries/team/invitations.ts"
  - "apps/web/src/lib/queries/team/invite-link.ts"
  - "apps/web/src/lib/queries/team/teams.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/subscriptionStatus.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/subscriptionStatusTrialEnd.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/domain/customer_repo.rs"
  - "crates/teams/src/domain/team_repo.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/admission.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "crates/teams/src/domain/team_service/test/personal_plans.rs"
  - "crates/teams/src/inbound/axum_router/test.rs"
  - "crates/teams/src/outbound/customer_repo.rs"
  - "crates/teams/src/outbound/customer_repo/personal_plans.rs"
  - "crates/teams/src/outbound/customer_repo/test.rs"
  - "crates/teams/src/outbound/customer_repo/test/personal_plans.rs"
  - "crates/teams/src/outbound/customer_repo/test/seat_requests.rs"
  - "crates/teams/src/outbound/team_repo.rs"
  - "docs/agent-guide/login.md"
  - "docs/agent-guide/onboarding.md"
  - "docs/agent-guide/settings.md"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/user/stripe/change_plan.rs"
  - "services/authentication_service/src/api/user/stripe/create_checkout_session_v2.rs"
  - "services/authentication_service/src/api/user/stripe/mod.rs"
  - "services/authentication_service/src/api/user/stripe/shared.rs"
  - "services/authentication_service/src/api/user/stripe/shared/test.rs"
  - "services/authentication_service/src/outbound/stripe_consumers.rs"
  - "services/authentication_service/src/outbound/subscription_checkout.rs"
  - "services/authentication_service/src/outbound/subscription_checkout/test.rs"
  - "services/authentication_service/src/outbound/subscription_plan.rs"
  - "services/authentication_service/src/service/subscription_checkout.rs"
  - "services/authentication_service/src/service/subscription_checkout/test.rs"
  - "services/authentication_service/src/service/subscription_status.rs"
  - "services/authentication_service/src/service/subscription_status/test.rs"
severity: user-facing
source: backfilled
---

# fix(teams): a team is all free or all paid, and nobody on it pays for their own plan

[#13165](https://github.com/macro-inc/macro/pull/13165), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A team should be entirely free or entirely paid. Upgrading a free team should upgrade every seat, and nobody on a team should pay for a plan of their own. Today:

- A team owner's checkout always bought one seat, but when the subscription started, every member got a paid plan (`team_user.plan` defaults to Premium). Members had paid access with no seat billed. The first visible failure was a plan change: the owner moved their own seat from Pro to Business, which deleted the team's only Pro seat item. Every later move of another member answered 500 `No matching line item`, because their plan had no Stripe item behind it. Removing or downgrading those members fails the same way.
- Joining a team left the joiner's personal subscription running. On a paid team they were billed twice; on a free team the team had paying members. Members of a team could also still buy or change a personal plan.
- The invite and direct joins repeated the same billing, roles and undo steps (about 200 lines each), and billed the seat outside the team billing guard, so a join could race the team starting to pay.

## Fix

```
upgrade:  owner checkout ─ qty N (billable members) ─► subscription.created
            └─ under the team billing guard: every billable member → the plan,
               seat item quantity := member count (absolute; a retry is a no-op)

join:     team billing guard ─► membership row ─► admit_member:
            paying team: bill one seat (plan new members get) ─► add seat roles
            ─► release guard ─► team channels
            ─► end personal plan (refund unused time to card; cannot be undone, so last)
            a failed step undoes the ones before it, under the guard
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/billing-lab/core/billing-simulation.test.ts`
- `apps/web/src/features/billing-lab/create-billing-lab.test.ts`
- `apps/web/src/features/billing-lab/views/team-previews.test.tsx`
- `apps/web/src/features/onboarding/tests/fake-onboarding-context.ts`
- `apps/web/src/features/onboarding/views/onboarding-flow-view.test.tsx`
- `apps/web/src/features/settings/components/billing-plan-card.test.tsx`
- `apps/web/src/features/settings/core/billing-state.test.ts`
- `apps/web/src/features/settings/views/billing-settings.test.tsx`
- `apps/web/src/features/team-invitations/TeamInviteLinkAcceptance.test.tsx`

## Prior art

_not recorded_

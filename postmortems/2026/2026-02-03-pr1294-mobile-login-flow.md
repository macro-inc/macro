---
pr: 1294
title: "fix: mobile login flow"
date: 2026-02-03
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/UnifiedListEmptyState.tsx"
  - "js/app/packages/app/component/auth/EmailForm.tsx"
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/auth/LoginOptions.tsx"
  - "js/app/packages/app/component/auth/VerifyForm.tsx"
  - "js/app/packages/app/constants/routerBase.ts"
  - "js/app/packages/core/auth/email.ts"
  - "js/app/packages/core/component/AI/component/input/useChatInput.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatMarkdownArea.tsx"
  - "js/app/packages/core/email-link/index.ts"
  - "js/app/packages/macro-icons/arcanum/arcanum-009.svg"
severity: user-facing
source: enriched
---

# fix: mobile login flow

[#1294](https://github.com/macro-inc/macro/pull/1294), merged 2026-02-03.

## Symptom

Native mobile login could use incorrect auth paths and redirect unauthenticated users to signup.

## Root cause

`Layout.tsx` hardcoded the web base in its auth paths, and `BasePathComponent` sent unauthenticated users to `/signup` regardless of platform.

## Fix

`Layout.tsx` and `Root.tsx` use the shared router base, and the native mobile redirect goes to `/login`. The login UI adapts to the virtual keyboard and uses pointer-down events for touch actions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#29](https://github.com/macro-inc/macro/pull/29): Addressed routing during onboarding.
- [#1072](https://github.com/macro-inc/macro/pull/1072): Addressed auth query and effect handling in the root component.

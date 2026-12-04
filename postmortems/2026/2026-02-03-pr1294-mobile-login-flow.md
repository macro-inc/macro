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
source: backfilled
---

# fix: mobile login flow

[#1294](https://github.com/macro-inc/macro/pull/1294), merged 2026-02-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the login/auth flow for native mobile (Tauri) platforms.

- **Router base path**: Extracted hardcoded `/app/...` auth URLs into a shared `routerBase` constant so routing works on both web and native mobile.
- **Mobile auth redirect**: Unauthenticated mobile users go to `/login` instead of `/signup`.
- **Login UI on mobile**: Hides the 3D wireframe when the virtual keyboard is open, adjusts borders/layout accordingly, and uses `onPointerDown` instead of `onClick` on touch devices so buttons work before the keyboard dismisses.
- **Chat input polish**: Reduced right padding on touch devices, fixed send button sizing, changed base font size to `text-sm`, updated placeholder punctuation.
- **Minor cleanup**: Swapped some arcanum icons, fixed a malformed SVG attribute.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

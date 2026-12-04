---
pr: 8061
title: "fix(sharing): open list-item share dialogs in app context"
date: 2026-10-14
area: "sharing"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/AppProviders.tsx"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/lib/core/component/TopBar/shareModal.test.tsx"
  - "apps/web/src/routes/shells.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(sharing): open list-item share dialogs in app context

[#8061](https://github.com/macro-inc/macro/pull/8061), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fix list-item context-menu Share crashing before the dialog opens because its recipient composer cannot access `GlobalAppStateProvider`.
- Mount the app dialog host inside `AppProviders`, while retaining hosts on standalone auth, booking/form-response, and meeting shells.
- Add regression coverage for app context, menu disposal, app teardown, and reopening with fresh context; update the browser guide.

## How it was found

_not recorded_

## Prevention

- 79 focused tests passed across ShareModal, ShareButton, global sharing, and dialog suites.
- `bun run type-check` passed.
- `just check` passed (existing warn-only diagnostics unchanged).
- Browser: reproduced the original missing-app-context error; verified right-click Share, recipient/message inputs, cancellation, reopening autofocus, and standalone confirmation using a synthetic row and mocked identity. No shares were submitted.

## Prior art

_not recorded_

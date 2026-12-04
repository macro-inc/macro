---
pr: 10953
title: "fix(passwords): say when Macro can't be reached instead of a generic failure"
date: 2026-11-16
area: "passwords"
crates:
  - "web"
paths:
  - "apps/web/src/features/passwords/components/failure-notice.tsx"
  - "apps/web/src/features/passwords/components/item-detail.tsx"
  - "apps/web/src/features/passwords/context/passwords-context.tsx"
  - "apps/web/src/features/passwords/primitives/vault.ts"
  - "apps/web/src/features/passwords/queries/source.ts"
  - "apps/web/src/features/passwords/tests/source.test.ts"
  - "apps/web/src/features/passwords/tests/unreachable.test.tsx"
  - "apps/web/src/features/passwords/views/vault-view.tsx"
  - "apps/web/src/lib/i18n/locales/en/passwords.ts"
  - "docs/agent-guide/passwords.md"
severity: user-facing
source: backfilled
---

# fix(passwords): say when Macro can't be reached instead of a generic failure

[#10953](https://github.com/macro-inc/macro/pull/10953), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

When the browser couldn't reach Macro (offline, or a proxy in front of the app answering 502), selecting a password showed the generic "Could not complete this action" banner and "Username unavailable". Password, Website and Notes still rendered from the cached list, so the vault looked live and the message pointed at the item rather than the connection. The request never reached the server, so server logs had nothing.

## Fix

- `queries/source.ts`: `NETWORK_ERROR` (no answer, or a gateway's 502–504) maps to a new `unreachable` failure. List and folder reads map gateway statuses the same way, and `isUnreachable` recognises their thrown errors. The `passwords.username` span keeps the raw error code.
- `primitives/vault.ts`: `unreachable()` is true when the last item request or the latest list reload got no answer. `retryConnection()` reloads the list and folders, and reselects the item so its username loads again. Reselecting also recovers, as before.
- `components/failure-notice.tsx`: one alert component for item and draft failures, used by the detail banner and the draft form. It says "Can't reach Macro. Check your connection." for `unreachable`.
- `components/item-detail.tsx`: the username row says the same instead of "Username unavailable".
- `views/vault-view.tsx`: a notice with Retry above the list while Macro is unreachable, so cached rows don't pass for current.
- A 401 still refreshes the session once and retries (now covered for username reads).
- Docs: `docs/agent-guide/passwords.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/passwords/tests/source.test.ts`
- `apps/web/src/features/passwords/tests/unreachable.test.tsx`

## Prior art

_not recorded_

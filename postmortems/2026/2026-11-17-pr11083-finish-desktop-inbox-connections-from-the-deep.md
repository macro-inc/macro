---
pr: 11083
title: "fix(email): finish desktop inbox connections from the deep link"
date: 2026-11-17
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/auth/EmailAuth.test.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/auth/tests/inbox-link-deep-link.test.tsx"
  - "docs/agent-guide/login.md"
severity: user-facing
source: backfilled
---

# fix(email): finish desktop inbox connections from the deep link

[#11083](https://github.com/macro-inc/macro/pull/11083), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Connecting another inbox from the desktop app never finished. After the
provider's consent in the system browser, the app came back to the
foreground, toasted "Missing link id in callback URL" and returned to the
previous view without connecting anything. This affected Gmail and Outlook,
calendar consent and reconnects alike, since they all return through
`macro:///inbox-link-callback`. The web app was unaffected. Production
analytics show no desktop callback ever reporting `connected`; every one
reported `missing_link_id`, recorded on the route the user had left.

## Fix

The parameters survive every hop except the last one:

```
auth service ── 303 ─▶ macro:///inbox-link-callback?link_id=…&token=…
Tauri deep link ─────▶ `navigate` event { path, query }        (query intact)
navigation bridge ───▶ Solid Router navigate(path?query)
split router ────────▶ takes the navigation over:
                         1. mounts the callback route           ◀─ old code read link_id here
                         2. writes the URL to Solid Router a task later (deliberate)
```

`EmailLinkCallback` read `link_id` from Solid Router's `useSearchParams` once
at setup and acted on it in `onMount`. At that moment Solid Router's location
was still the route the user left, so `link_id` was missing. On the web the
callback is a page load, so the location is already the callback's when it
mounts. Desktop sign-in (`macro:///login?token=…`) takes the same path and
works because `Login` reads `token` reactively.

The callback now renders its handler only once Solid Router's location shows
the callback route (`useMatch` on the route resolved against the router
base). From then on its query is the callback's, so the handler's reads,
including the stashed return layout keyed by `link_id`, are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/EmailAuth.test.tsx`
- `apps/web/src/features/auth/tests/inbox-link-deep-link.test.tsx`

## Prior art

_not recorded_

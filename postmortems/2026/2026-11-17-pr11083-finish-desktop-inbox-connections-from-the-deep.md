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
source: enriched
---

# fix(email): finish desktop inbox connections from the deep link

[#11083](https://github.com/macro-inc/macro/pull/11083), merged 2026-11-17.

## Symptom

Desktop inbox connections returned from provider consent with Missing link id in callback URL and did not connect.

## Root cause

`EmailLinkCallback` could mount before Solid Router updated its location, so its first parameter read came from the previous route.

## Fix

Wait for the inbox callback route to be current before acting on its query parameters in `EmailAuth.tsx`. Valid desktop deep links can then finish the connection.

## How it was found

Production callback analytics recorded `missing_link_id` on the previous route.

## Prevention

`inbox-link-deep-link.test.tsx` covers the navigation timing and `EmailAuth.test.tsx` covers callback handling.

## Prior art

- [#8172](https://github.com/macro-inc/macro/pull/8172): routed desktop email consent back through the native app.

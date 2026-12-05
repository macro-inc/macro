---
pr: 5211
title: "fix(welcome): fix welcome redirect"
date: 2026-07-27
area: "welcome"
crates:
  - "web"
paths:
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: enriched
---

# fix(welcome): fix welcome redirect

[#5211](https://github.com/macro-inc/macro/pull/5211), merged 2026-07-27.

## Symptom

Opening the welcome route outside the native mobile app redirected to the login route.

## Root cause

The non-native branch of the welcome route in `routes/Root.tsx` rendered `Navigate` with `/login`.

## Fix

Render `Login` in place for the non-native branch. Keep `MobileAuthWelcome` for native mobile.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 9922
title: "fix(auth): keep Android Google sign-in through app update reloads"
date: 2026-11-06
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/auth/useSsoLogin.test.ts"
  - "apps/web/src/features/auth/useSsoLogin.ts"
  - "apps/web/tauri/src-tauri/README.md"
  - "docs/agent-guide/login.md"
severity: user-facing
source: enriched
---

# fix(auth): keep Android Google sign-in through app update reloads

[#9922](https://github.com/macro-inc/macro/pull/9922), merged 2026-11-06.

## Symptom

A first Android Google sign-in could create the account and still return to Login. Retrying could then succeed immediately.

## Root cause

A bundle reload could interrupt the auth sheet result or occur after redemption but before identity refresh saved the login hint. The earlier reload hold ended before redemption.

## Fix

`useSsoLogin.ts` holds reloads through native session login and records the login hint before an identity refresh can be interrupted.

## How it was found

Android event sequences showed a successful login followed by a same-process WebView restart onto Login.

## Prevention

`apps/web/src/features/auth/useSsoLogin.test.ts` covers native sign-in persistence across reload timing.

## Prior art

- [#9273](https://github.com/macro-inc/macro/pull/9273): added the shorter reload hold for the native auth sheet.

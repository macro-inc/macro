---
pr: 735
title: "fix(integrations): don't say 'You added this server yourself' for built-in directory apps"
date: 2026-12-10
area: "integrations"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/connections/connection-source.test.ts"
  - "apps/web/src/features/settings/connections/connection-source.tsx"
  - "apps/web/src/lib/i18n/locales/en/settings-integrations.ts"
  - "postmortems/2026/2026-12-10-pr735-don-t-say-you-added-this-server-yourself-for-built-in-directory-apps.md"
severity: user-facing
source: written
---

# fix(integrations): don't say 'You added this server yourself' for built-in directory apps

[#735](https://github.com/macro-inc/macro-internal/pull/735).

## Symptom

In Settings → Integrations, catalog apps the user never added (Linear, Notion,
and others) showed a "Custom" pill whose hover said "You added this server
yourself".

## Root cause

The connectors backend reports `custom` for every connection dialed directly:
servers the user added by URL and vendors' own servers from Macro's native app
directory (`SourceKind::Native` and the shipped catalog both map to
`Provider::Custom`). `connection-source.tsx` gave every `custom` source the
"Custom" name and the added-it-yourself notice.

## Fix

The web tells the two apart by the subject's `host`, which only server rows
built from a `server` target carry. Servers added by URL keep "Custom" and the
added-it-yourself text; vendor servers are named "Direct" with a "Connects
directly" notice that the connection goes straight to the app's own server.

## How it was found

QA report with screenshots; root cause found by reading the code.

## Prevention

Unit tests in `connection-source.test.ts` assert a catalog app reached at its
own server is never named "Custom" or told the user added it.

## Prior art

#453 introduced the provider pill and notices, folding vendor servers into
`custom`; no earlier fix in this area.

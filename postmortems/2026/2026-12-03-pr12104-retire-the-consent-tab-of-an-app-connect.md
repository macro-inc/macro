---
pr: 12104
title: "fix(connectors): retire the consent tab of an app connect"
date: 2026-12-03
area: "connectors"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/connectors/connect.test.ts"
  - "apps/web/src/lib/queries/connectors/connect.ts"
severity: user-facing
source: "written"
---

# fix(connectors): retire the consent tab of an app connect

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#12104](https://github.com/macro-inc/macro/pull/12104), merged 2026-12-03.

## Symptom

A catalog app's consent tab could remain on the provider page after the connection timed out.

## Root cause

`reserveOauthPopup` dropped the opener. Once the tab reached another origin, the browser refused the navigation attempted by `finishTab`.

## Fix

`oauth-popup.ts` lets catalog app connections retain their opener, and `connect.ts` uses that option for catalog app keys. `finishTab` catches navigation refusal so it does not fail the connection flow.

## How it was found

An end-to-end run left the tab open, and a Chromium reproduction recorded `SecurityError` when the opener had been removed.

## Prevention

The retired connector’s `oauth-popup.test.ts` and `apps/web/src/lib/queries/connectors/connect.test.ts` cover opener selection and tab retirement.

## Prior art

- [#9603](https://github.com/macro-inc/macro/pull/9603): Introduced callback-based retirement for page-based connection tabs.

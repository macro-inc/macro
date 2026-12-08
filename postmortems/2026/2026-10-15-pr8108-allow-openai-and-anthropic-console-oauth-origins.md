---
pr: 8108
title: "fix(auth): allow OpenAI and Anthropic console OAuth origins"
date: 2026-10-15
area: "auth"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/origins.ts"
severity: internal
source: enriched
---

# fix(auth): allow OpenAI and Anthropic console OAuth origins

[#8108](https://github.com/macro-inc/macro/pull/8108), merged 2026-10-15.

## Symptom

Connector scans from developer consoles could fail with an invalid OAuth origin error.

## Root cause

The identity provider's shared origin allowlist omitted the developer console origins.

## Fix

Add the connector console origins to `infra/stacks/fusionauth-instance/origins.ts`. The shared list applies across environments.

## How it was found

A connector scan returned an invalid origin error.

## Prevention

No new regression test added.

## Prior art

- [#5823](https://github.com/macro-inc/macro/pull/5823): Added another connector's OAuth origin to the same allowlist.

---
pr: 4049
title: "fix: contacts service deployment"
date: 2026-06-12
area: "repo"
crates: []
paths:
  - "infra/stacks/contacts-service/index.ts"
  - "infra/stacks/contacts-service/service.ts"
severity: internal
source: enriched
---

# fix: contacts service deployment

[#4049](https://github.com/macro-inc/macro/pull/4049), merged 2026-06-12.

## Symptom

_not recorded_

## Root cause

The Contacts Service container definition omitted the configured container secrets.

## Fix

Pass `containerSecrets` to the service container in `infra/stacks/contacts-service/service.ts`. This makes the configured secrets available to the running container.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 1747
title: "fix: openai key in infra"
date: 2026-03-02
area: "repo"
crates: []
paths:
  - ".env-local.enc"
  - ".env-localdev.enc"
  - "infra/stacks/document-cognition-service/Pulumi.dev.yaml"
  - "infra/stacks/document-cognition-service/Pulumi.prod.yaml"
severity: user-facing
source: enriched
---

# fix: openai key in infra

[#1747](https://github.com/macro-inc/macro/pull/1747), merged 2026-03-02.

## Symptom

_not recorded_

## Root cause

The dev and prod cognition stack configs both pointed the `openai_api_key` setting at the previous secret name.

## Fix

`Pulumi.dev.yaml` and `Pulumi.prod.yaml` point the setting at the designated API key secret. The local and local-dev encrypted environment files also update `OPENAI_API_KEY`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

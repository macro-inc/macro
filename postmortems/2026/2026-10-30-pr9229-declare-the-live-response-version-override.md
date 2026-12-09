---
pr: 9229
title: "fix(opensearch): declare the live response-version override"
date: 2026-10-30
area: "opensearch"
crates: []
paths:
  - "infra/stacks/opensearch/index.ts"
severity: internal
source: enriched
---

# fix(opensearch): declare the live response-version override

[#9229](https://github.com/macro-inc/macro/pull/9229), merged 2026-10-30.

## Symptom

Production releases repeatedly planned the same OpenSearch advanced-options update.

## Root cause

The domains already had the response-version override enabled, but the Pulumi stack did not declare the setting.

## Fix

`infra/stacks/opensearch/index.ts` declares the live value of `override_main_response_version`. The preview no longer proposes changing the domains.

## How it was found

Pulumi showed a recurring update, and the root endpoint showed the effective version override.

## Prevention

No new regression test added.

## Prior art

None found.

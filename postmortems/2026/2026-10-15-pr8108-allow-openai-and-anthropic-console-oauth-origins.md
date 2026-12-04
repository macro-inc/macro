---
pr: 8108
title: "fix(auth): allow OpenAI and Anthropic console OAuth origins"
date: 2026-10-15
area: "auth"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/origins.ts"
severity: internal
source: backfilled
---

# fix(auth): allow OpenAI and Anthropic console OAuth origins

[#8108](https://github.com/macro-inc/macro/pull/8108), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

OpenAI connector scans fail with `invalid_request - Invalid origin uri https://platform.openai.com` because FusionAuth does not allow the developer console origin.

## Fix

- Add `https://platform.openai.com`, `https://platform.claude.com`, and `https://console.anthropic.com` to the shared FusionAuth origin allowlist for local, dev, and prod. ChatGPT and Claude chat origins are already allowed.
- Deployment uses the manual Deploy FusionAuth Instance workflow; this stack is not included in deployments on merge.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

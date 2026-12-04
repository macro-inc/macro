---
pr: 58
title: "fix(insight): update insight service iac to use correct base path"
date: 2025-11-11
area: "insight"
crates: []
paths:
  - "infra/stacks/insight-service/service.ts"
severity: internal
source: enriched
---

# fix(insight): update insight service iac to use correct base path

[#58](https://github.com/macro-inc/macro/pull/58), merged 2025-11-11.

## Symptom

_not recorded_

## Root cause

In `infra/stacks/insight-service/service.ts`, `InsightService` set the image build context to the repository root.

## Fix

The stack now sets `imagePath` to `../../../rust/cloud-storage`. This makes the cloud storage workspace the build context for the existing `Dockerfile`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

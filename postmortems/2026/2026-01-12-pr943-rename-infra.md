---
pr: 943
title: "fix(lambda): rename infra"
date: 2026-01-12
area: "lambda"
crates: []
paths:
  - "infra/stacks/cloud-storage-service/docx-unzip-handler-lambda.ts"
  - "infra/stacks/document-text-extractor/document-text-extractor.ts"
severity: internal
source: backfilled
---

# fix(lambda): rename infra

[#943](https://github.com/macro-inc/macro/pull/943), merged 2026-01-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Somehow the just build lambdas have been renamed from kebab case to snake case. This pr updates the infra to reflect the current naming

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

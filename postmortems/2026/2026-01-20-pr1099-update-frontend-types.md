---
pr: 1099
title: "fix(ci): update frontend types"
date: 2026-01-20
area: "ci"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/client.ts"
  - "js/app/packages/service-clients/service-cognition/generated/client.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/createMacroRequest.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/createMacroRequestRequiredDocs.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/getMacroPathParams.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/getMacroPermissionsResponseV2.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/getMacroResponse.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/macro.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/macroRequiredDocs.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/macroResponse.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/macroResponseRequiredDocs.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/macrosResponse.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/patchMacroRequest.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/patchMacroRequestColor.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/patchMacroRequestIcon.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/patchMacroRequestPrompt.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/patchMacroRequestRequiredDocs.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/patchMacroRequestTitle.ts"
  - "js/app/packages/service-clients/service-cognition/openapi.json"
  - "js/app/packages/service-clients/service-email/generated/schemas/createDraftRequest.ts"
  - "js/app/packages/service-clients/service-email/generated/schemas/createDraftRequestSendTime.ts"
  - "js/app/packages/service-clients/service-email/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-email/openapi.json"
severity: ci
source: enriched
---

# fix(ci): update frontend types

[#1099](https://github.com/macro-inc/macro/pull/1099), merged 2026-01-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removed legacy Macro prompt calls from `service-cognition/client.ts` and removed their generated client methods and schemas. The email draft schemas and OpenAPI definition now include a send time field.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

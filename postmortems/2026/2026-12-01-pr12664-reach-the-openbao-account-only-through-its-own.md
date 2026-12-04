---
pr: 12664
title: "fix(openbao): reach the OpenBao account only through its own OIDC session"
date: 2026-12-01
area: "openbao"
crates: []
paths:
  - "infra/stacks/openbao/AGENTS.md"
  - "infra/stacks/openbao/Pulumi.dev.yaml"
  - "infra/stacks/openbao/README.md"
  - "infra/stacks/openbao/account.ts"
  - "infra/stacks/openbao/index.ts"
  - "infra/stacks/openbao/jwt-signing-key.test.ts"
  - "infra/stacks/openbao/jwt-signing-key.ts"
severity: internal
source: enriched
---

# fix(openbao): reach the OpenBao account only through its own OIDC session

[#12664](https://github.com/macro-inc/macro/pull/12664), merged 2026-12-01.

## Symptom

The OpenBao stack's deployment boundary allowed changes outside the intended deployment role.

## Root cause

The account provider assumed its deployment role from the main account, and the stack managed an inline policy on the document storage task role.

## Fix

`account.ts` reads the OpenBao account credentials directly from the workflow's dedicated profile. `jwt-signing-key.ts` stops managing the task role's inline policy.

## How it was found

_not recorded_

## Prevention

`openbao/jwt-signing-key.test.ts` updates expectations for signing-key permissions and deployment ownership.

## Prior art

- [#12606](https://github.com/macro-inc/macro/pull/12606): Moved deployment to the CI approval and OIDC flow.

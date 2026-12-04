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
source: backfilled
---

# fix(openbao): reach the OpenBao account only through its own OIDC session

[#12664](https://github.com/macro-inc/macro/pull/12664), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

The `openbao` stack moves to CI-only deploys through GitHub OIDC (#12606).
Two parts of it didn't fit that:
- **The DSS inline policy.** It wrote an inline policy (`aws.iam.RolePolicy`)
  on the document storage task role in the main account. CI must not be able
  to change what that role may do, and IAM can't limit the content of an
  inline policy.
- **The provider's role hop.** Its OpenBao-account provider assumed
  `openbao:deployRoleArn` from main-account credentials. So the deploy roles
  had to trust a main-account role, which any main-account administrator
  could rewrite to enter the OpenBao account without the environment
  approval.

## Fix

- **Provider** (`account.ts`): it reads the `openbao` AWS profile, which
  `deploy-openbao.yml` writes from its own GitHub OIDC session in the OpenBao
  account. That is the deploy role for `up`, the read-only preview role for a
  preview. No main-account principal can assume into that account.
  `openbao:deployRoleArn` now only names the key policies' administrator,
  and previews no longer override it.
- **Signing key** (`jwt-signing-key.ts`): the stack creates no IAM resource
  for the key.
  - The key policy keeps granting the DSS role `kms:Sign` (ES256),
    `kms:GetPublicKey` and `kms:DescribeKey`, naming it by its fixed ARN.
  - The identity half is `openbao-passwords-jwt-sign`, a static policy that
    `openbao-ci` (#12606) applies by hand.
- **Tests and docs:** tests assert the profile and that no IAM resource is
  created. README and AGENTS.md describe both.

Nothing is deleted in AWS: the removed `RolePolicy` was never deployed (both
DSS roles have no inline policies today).

**Merge before the first `deploy-openbao` run, with #12606.**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/stacks/openbao/jwt-signing-key.test.ts`

## Prior art

_not recorded_

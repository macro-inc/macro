# openbao-ci stack

## What it is

The main-account IAM roles GitHub Actions assumes, through OIDC, to preview and
deploy the `openbao` stacks (`.github/workflows/deploy-openbao.yml`, generated
from `xtask_workflows`' `deploy_openbao.rs`). No long-lived AWS key deploys
OpenBao.

## How it works

- `openbao-deploy-main-<env>` trusts only GitHub's token for the
  `openbao-<env>` environment on `main`. It may change exactly the
  main-account resources of the account vault (`vault.ts`) for that
  environment, with no IAM write but `PassRole` of the Firehose role to Logs.
  It can't assume anything in the OpenBao account.
- `openbao-preview-main` trusts this workflow on any branch and reads
  metadata only. Anyone who can push a branch can edit the workflow there and
  get these read-only credentials (and `openbao-preview`'s); that is accepted
  so branches can be previewed.
- `openbao-passwords-jwt-sign`, an inline policy on each existing
  `cloud-storage-service-role-<env>` (managed here by role name; the role
  stays `cloud-storage-service`'s): `kms:Sign` (ES256), `kms:GetPublicKey`
  and `kms:DescribeKey` on the key aliased `alias/passwords-jwt-<env>` in the
  OpenBao account. It is the identity half of the grant whose key policy the
  `openbao` stack owns, and it lives here so CI never writes to that role.
- The OpenBao-account roles (`openbao-deploy-<env>`, `openbao-preview`) are
  created by hand (account bootstrap, "Deploy roles") and trust GitHub's OIDC
  provider in that account with the same claims, never a main-account role:
  otherwise any main-account administrator could rewrite a role here and walk
  in. The workflow holds both sessions as the `openbao` and `main` profiles.
- Every trust also pins `repository_id`.

## Start here

- `policies.ts`: every trust and permission document, pure and tested.
- `index.ts`: the three roles and the document storage signing policies.

## Checks

From `infra/`: `bun test stacks/openbao-ci`, `bun run check`,
`bunx biome check stacks/openbao-ci`.

## Gotchas

- Deployed by hand, by an administrator: `pulumi up --stack
  macro-inc/openbao-ci/prod`. Never let the workflow's roles change their own
  stack; it is not in `services-config.json` on purpose.
- Before these roles exist, create the `openbao-dev` and `openbao-prod` GitHub
  environments with required reviewers and a `main`-only branch rule. A job
  that names a missing environment creates it unprotected, and its token would
  then satisfy the deploy trust.
- A new main-account resource in the `openbao` stack needs a statement in
  `deployPolicy` first, or its deploy fails with `AccessDenied`.
- The legacy main-account vault in the `openbao` stack's `index.ts` is not
  covered: a run that changes it (an `image/` bump rebuilds its image too) or
  removes it needs an administrator, by hand, until that code is gone.
- `cloud-storage-service` must keep not managing its role's inline policies
  (no `inlinePolicies`, no `RolePoliciesExclusive`), or its next deploy
  deletes `openbao-passwords-jwt-sign` and DSS loses signing. The role name
  `cloud-storage-service-role-<env>` is load-bearing here and in the
  `openbao` stack's key policy; renaming or replacing the role breaks both.
- The GitHub OIDC provider belongs to the prod `observability` stack; don't
  create a second one.

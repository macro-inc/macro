# openbao-ci stack

The main-account IAM roles GitHub Actions assumes through OIDC to preview and
deploy the `openbao` stacks (`.github/workflows/deploy-openbao.yml`, generated
from `xtask_workflows`' `deploy_openbao.rs`); no long-lived AWS key deploys
OpenBao. `policies.ts` holds every trust and permission document, pure and
tested.

## Gotchas

- Deployed by hand, by an administrator (`pulumi up --stack
  macro-inc/openbao-ci/prod`). Never let the workflow's roles change their own
  stack; it is not in `services-config.json` on purpose.
- `openbao-deploy-main-<env>` trusts only the `openbao-<env>` environment on
  `main` and may change exactly that environment's main-account vault
  resources, with no IAM write but `PassRole` of the Firehose role to Logs.
- `openbao-preview-main` trusts any branch and reads metadata only; anyone who
  can push a branch can get these read-only credentials, accepted so branches
  can be previewed. Every trust also pins `repository_id`.
- The `openbao-dev` and `openbao-prod` GitHub environments need required
  reviewers and a `main`-only branch rule before these roles exist: a job
  naming a missing environment creates it unprotected, and its token would
  satisfy the deploy trust.
- The OpenBao-account roles are created by hand and trust GitHub's OIDC
  provider in that account, never a main-account role, or any main-account
  administrator could rewrite a role here and walk in.
- A new main-account resource in the `openbao` stack needs a statement in
  `deployPolicy` first, or its deploy fails with `AccessDenied`. The legacy
  main-account vault in that stack's `index.ts` isn't covered: changing or
  removing it (an `image/` bump too) needs an administrator by hand.
- `openbao-passwords-jwt-sign` is an inline policy on each existing
  `cloud-storage-service-role-<env>` (KMS sign on `alias/passwords-jwt-<env>`
  in the OpenBao account), kept here so CI never writes to that role.
  `cloud-storage-service` must keep not managing its role's inline policies
  (no `inlinePolicies`, no `RolePoliciesExclusive`), or its next deploy
  deletes the policy and DSS loses signing. Renaming or replacing that role
  breaks this stack and the `openbao` key policy.
- The GitHub OIDC provider belongs to the prod `observability` stack; never
  create a second one.

## Checks

From `infra/`: `bun test stacks/openbao-ci`, `bunx biome check
stacks/openbao-ci`.

# Releases stack

## Scope

- Owns the release artifact buckets, CDN, DNS, publisher IAM, and write
  monitoring for `releases.macro.com`.
- Deploy `macro-inc/releases/prod` manually in the main AWS account. The
  stack is outside automated service deploys and the local S3 catalog.

## Checks

- From `infra/` run `bun install --frozen-lockfile`, `bun run check`, and
  `bunx biome check stacks/releases package.json`.
- Run `bun run test:releases` for the IAM, bucket, and alarm filter contracts.

## Gotchas

- Publisher OIDC trust policies pin `macro-inc/macro-internal` (`repository_id`),
  `sub`, `ref`, and `job_workflow_ref` directly (`refs/tags/v*` for release
  publishing, `refs/heads/main` for CEF publishing) without GitHub environments.
- The prod [observability stack](../observability/README.md) owns the GitHub
  OIDC provider. This stack trusts its ARN.
- The `refs/tags/v*` condition enforces version tags in AWS STS, which does
  not map GitHub's `ref_type` claim.
- Object Lock lets publishers set retention on individual artifact versions.
  Leave bucket-wide default retention unset so pointers can stay mutable.
- CloudFront access logs use the dedicated logs bucket with ACLs enabled.
  The artifact bucket uses bucket-owner-enforced ownership and CloudFront OAC.
- Attach the managed publisher policy when adding a CI role. Add the role to
  the unexpected-write filter if its writes should bypass the alarm.
- CloudTrail records artifact object writes. The alarm sends unexpected-write
  alerts to the shared CloudTrail SNS topic. The logs bucket retains trail
  records for 365 days and CloudFront logs for 90 days.

---
pr: 3015
title: "fix: sfs logging bucket ACL depends on ownership controls"
date: 2026-05-01
area: "repo"
crates: []
paths:
  - "infra/stacks/static-file-service/distribution.ts"
severity: internal
source: backfilled
---

# fix: sfs logging bucket ACL depends on ownership controls

[#3015](https://github.com/macro-inc/macro/pull/3015), merged 2026-05-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Add `dependsOn: [logBucketOwnership]` to the `BucketAclV2` resource so it waits for `BucketOwnershipControls` to propagate before setting the ACL
- Fixes prod deploy failure: `AccessControlListNotSupported: The bucket does not allow ACLs`

## How it was found

_not recorded_

## Prevention

- [ ] Pulumi preview shows no diff on dev (already deployed)
- [ ] Prod deploy succeeds

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_

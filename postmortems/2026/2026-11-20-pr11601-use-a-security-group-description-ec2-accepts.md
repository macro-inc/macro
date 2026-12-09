---
pr: 11601
title: "fix(observability): use a security group description EC2 accepts"
date: 2026-11-20
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/aws/flake.nix"
  - "infra/k8s/observability/aws/modules/rds.nix"
severity: internal
source: enriched
---

# fix(observability): use a security group description EC2 accepts

[#11601](https://github.com/macro-inc/macro/pull/11601), merged 2026-11-20.

## Symptom

The first observability AWS layer apply failed while creating the monitoring database security group.

## Root cause

The group description in `rds.nix` contained an apostrophe outside EC2's supported character set.

## Fix

Remove apostrophes from the description. Add a flake check for supported characters and the 255-character limit before apply.

## How it was found

The first apply reported the invalid group description.

## Prevention

`infra/k8s/observability/aws/flake.nix` checks security group and rule descriptions.

## Prior art

None found.

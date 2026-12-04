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
source: backfilled
---

# fix(observability): use a security group description EC2 accepts

[#11601](https://github.com/macro-inc/macro/pull/11601), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

EC2 accepts only `a-zA-Z0-9. _-:/()#,@[]+=&;{}!$*` in security group descriptions and reports a violation only at apply. The Grafana database's security group had an apostrophe in its description, so the first apply of the observability AWS layer failed to create it.

## Fix

- The description drops its apostrophes.
- The flake check refuses any security group or security group rule description outside EC2's character set or over 255 characters, so this fails at `nix flake check` instead of at apply.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

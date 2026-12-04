---
pr: 8123
title: "fix(observability): deploy dev PostgreSQL query monitoring"
date: 2026-10-15
area: "observability"
crates: []
paths:
  - "infra/stacks/database-observability/Pulumi.dev.yaml"
  - "infra/stacks/database-observability/README.md"
  - "infra/stacks/database-observability/monitoring-role.sql"
  - "infra/stacks/observability/Pulumi.prod.yaml"
  - "infra/stacks/observability/README.md"
  - "infra/stacks/observability/nixos/publish-image.py"
severity: internal
source: backfilled
---

# fix(observability): deploy dev PostgreSQL query monitoring

[#8123](https://github.com/macro-inc/macro/pull/8123), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

The first live dev PostgreSQL monitoring rollout exposed two bootstrap blockers:
RDS administrators cannot alter superuser-only role attributes, and the image
publisher imposed a 30 GiB AMI minimum on a collector configured with a 12 GiB root disk.

## Fix

- Reject privileged monitoring roles without attempting unsupported RDS attribute changes.
- Grant schema resolution for the statistics extension without application-table SELECT.
- Inherit the imported image snapshot's minimum root disk size.
- Record the reviewed images and dev collector deployment configuration.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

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
source: enriched
---

# fix(observability): deploy dev PostgreSQL query monitoring

[#8123](https://github.com/macro-inc/macro/pull/8123), merged 2026-10-15.

## Symptom

Development PostgreSQL monitoring failed to bootstrap its role and launch the collector with the configured disk size.

## Root cause

`monitoring-role.sql` attempted role attribute changes unavailable to the managed database administrator. The image publisher also forced a larger root disk minimum than the collector requested.

## Fix

`infra/stacks/database-observability/monitoring-role.sql` rejects privileged roles and grants schema usage for statistics views. `infra/stacks/observability/nixos/publish-image.py` inherits the image snapshot's minimum disk size, and the database observability stack adds development deployment settings.

## How it was found

The first live development rollout exposed both bootstrap failures.

## Prevention

No new regression test added.

## Prior art

None found.

---
pr: 211
title: "fix(iac): update all services to use the same datadog sidecar configuration and remove the back OTLP setup"
date: 2025-11-18
area: "iac"
crates: []
paths:
  - "infra/packages/resources/src/resources/datadog.ts"
  - "infra/stacks/cloud-storage-service/cloud-storage-service.ts"
  - "infra/stacks/cloud-storage-service/datadog.ts"
  - "infra/stacks/comms-service/comms-service.ts"
  - "infra/stacks/comms-service/datadog.ts"
  - "infra/stacks/connection-gateway/connection_gateway.ts"
  - "infra/stacks/connection-gateway/datadog.ts"
  - "infra/stacks/contacts-service/datadog.ts"
  - "infra/stacks/contacts-service/service.ts"
  - "infra/stacks/convert-service/datadog.ts"
  - "infra/stacks/convert-service/service.ts"
  - "infra/stacks/experiment-service/datadog.ts"
  - "infra/stacks/experiment-service/service.ts"
  - "infra/stacks/notification-service/datadog.ts"
  - "infra/stacks/notification-service/service.ts"
  - "infra/stacks/organization-service/datadog.ts"
  - "infra/stacks/organization-service/organization-service.ts"
  - "infra/stacks/search-processing-service/datadog.ts"
  - "infra/stacks/search-processing-service/service.ts"
  - "infra/stacks/search-service/datadog.ts"
  - "infra/stacks/search-service/service.ts"
  - "infra/stacks/static-file-service/datadog.ts"
  - "infra/stacks/static-file-service/static-file-service.ts"
  - "infra/stacks/unfurl-service/datadog.ts"
  - "infra/stacks/unfurl-service/unfurl-service.ts"
severity: internal
source: enriched
---

# fix(iac): update all services to use the same datadog sidecar configuration and remove the back OTLP setup

[#211](https://github.com/macro-inc/macro/pull/211), merged 2025-11-18.

## Symptom

Services using the infrastructure monitoring sidecar wrote data to disk at about 1.4 GB/s, as reported in the PR body.

## Root cause

The sidecar definitions enabled OTLP logs and the gRPC listener on port `4317` even though services did not use OTLP. The same settings appeared in stack-local copies.

## Fix

Disable those settings and remove the port mapping from `datadogAgentContainer` in `infra/packages/resources/src/resources/datadog.ts`. Switch the affected service stacks to the shared agent and log-router definitions and remove their local copies.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.

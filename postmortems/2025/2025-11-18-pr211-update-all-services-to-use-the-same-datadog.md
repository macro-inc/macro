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
source: backfilled
---

# fix(iac): update all services to use the same datadog sidecar configuration and remove the back OTLP setup

[#211](https://github.com/macro-inc/macro/pull/211), merged 2025-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR updates all services in infra to use the same datadog configuration from @resources. This standardizes things making updates easier. It also removes the bad OTLP configuration that was setup which was causing 1.4GB/s to be written to disk for all of the services using this datadog container.

We do not use OTLP anywhere at the moment so this is not needed to keep in the datadog configuration.

This spike should quickly resolve next time a service is deployed with this updated configuration.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

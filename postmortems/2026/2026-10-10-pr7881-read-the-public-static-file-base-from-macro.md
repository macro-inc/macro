---
pr: 7881
title: "fix(agent_harness_service): read the public static file base from macro_service_urls"
date: 2026-10-10
area: "agent_harness_service"
crates:
  - "agent_harness_service"
  - "macro_service_urls"
  - "static_file_service"
paths:
  - "crates/macro_service_urls/src/lib.rs"
  - "crates/macro_service_urls/src/test.rs"
  - "infra/packages/service/src/ecr.ts"
  - "infra/stacks/cloud-storage-cache/index.ts"
  - "services/agent_harness_service/src/config.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/static_file_service/src/api.rs"
  - "services/static_file_service/src/api/context.rs"
  - "services/static_file_service/src/api/file/put_presigned_url.rs"
  - "services/static_file_service/src/config.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: user-facing
source: enriched
---

# fix(agent_harness_service): read the public static file base from macro_service_urls

[#7881](https://github.com/macro-inc/macro/pull/7881), merged 2026-10-10.

## Symptom

New production agent harness tasks exited on startup with a missing static file URL env var. Rollback also failed to pull the prior image.

## Root cause

The image attachment engine became unconditional but read a local-only setting. Separately, ECR expiry removed untagged rollback images.

## Fix

Use `StaticFilePublicUrl` from `crates/macro_service_urls/src/lib.rs` for browser-facing file URLs. Supply the named instance proxy URL in local environment generation.

## How it was found

Production deployment logs showed missing-variable exits and image-pull failures.

## Prevention

Cover URL defaults and local instance environment behavior in `crates/macro_service_urls/src/test.rs` and `local_env/test.rs`.

## Prior art

- [#7842](https://github.com/macro-inc/macro/pull/7842): enabled the image attachment engine outside local environments.

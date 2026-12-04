---
pr: 6337
title: "fix(local-stack): don't gate the stack on LocalStack's DNS-dependent healthcheck"
date: 2026-09-10
area: "local-stack"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
severity: internal
source: backfilled
---

# fix(local-stack): don't gate the stack on LocalStack's DNS-dependent healthcheck

[#6337](https://github.com/macro-inc/macro/pull/6337), merged 2026-09-10.

## Symptom

`localstack/localstack:4` ships a healthcheck that shells out to `localstack status services --format=json`. That CLI probes `localhost.localstack.cloud` — a public hostname that has to resolve through DNS. On a machine that cannot reach public DNS, the probe takes **~40s** against its own **10s** timeout, so the container never reports healthy, `docker compose up -d --wait` exits 1, and the whole bring-up dies at the infra stage:

```
container macro-localstack-1 is unhealthy
Error: `docker` exited with exit status: 1
```

The application services never start. LocalStack itself is serving fine throughout — its HTTP readiness endpoint reports `sqs`/`dynamodb`/`s3`/`kms` available, and the container log says `Ready.`. Only the probe fails.

The container's own DNS is what breaks; its log shows the same failure fetching an unrelated cert:

```
Failed to resolve 'api.localstack.cloud' ([Errno -3] Temporary failure in name resolution)
```

## Root cause

_not recorded_

## Fix

Override just the probe to curl the readiness endpoint over loopback. Measured inside the running container:

| probe | time |
| --- | --- |
| `localstack status services --format=json` (image default) | **40.37s** → exceeds the 10s timeout |
| `curl -fsS http://localhost:4566/_localstack/health` | **0.072s** |

## How it was found

_not recorded_

## Prevention

- `cargo check -p xtask_local --features local-stack` — clean.
- `just check` — OK, no warnings.
- Replacement probe verified against a live `macro-localstack-1` (timings above).

Not exercised: a full `stack up` on a machine with working DNS. The generated compose output is gitignored and no test or fixture asserts the localstack block, so this is generator-only.

## Prior art

_not recorded_

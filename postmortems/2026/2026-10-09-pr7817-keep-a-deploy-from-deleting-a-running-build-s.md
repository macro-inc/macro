---
pr: 7817
title: "fix(web): keep a deploy from deleting a running build's chunks"
date: 2026-10-09
area: "web"
crates:
  - "web"
paths:
  - "apps/web/scripts/retain-recent-builds.sh"
  - "apps/web/scripts/retain-recent-builds.test.ts"
  - "apps/web/src/lib/core/agent-fold/client.test.ts"
  - "apps/web/src/lib/core/agent-fold/client.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
  - "apps/web/src/lib/core/agent-session/load-telemetry.ts"
  - "infra/stacks/web-app/index.ts"
severity: user-facing
source: backfilled
---

# fix(web): keep a deploy from deleting a running build's chunks

[#7817](https://github.com/macro-inc/macro/pull/7817), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

**The deploy stops passing `--delete`.** Each deploy records the keys it publishes; `retain-recent-builds.sh` removes only what the last ten records no longer refer to between them. It runs last, after every publishing step, so a failure anywhere above retires nothing — the same discipline `prune-old-brotli-from-s3.sh` already follows for the cache WASM, whose comment names this exact hazard.

Safety properties, each covered by a test:
- nothing the build being published just wrote is ever deleted, whatever the records say
- it refuses to prune output with no `index.html` in it, so a broken build can't take the live assets with it
- objects it doesn't own — the archive, the cache WASM, the records — are left alone

The window counts the build being published, so ten means this one and the nine before it.

**A worker that never loaded now says so.** `AgentFoldWorkerUnavailable` names the chunk (its hash identifies the stranded build) and explains the cause, and the load span classifies it `worker_unavailable` rather than `fold` — so it groups on its own in Datadog instead of hiding among real fold failures.

## How it was found

_not recorded_

## Prevention

- `bun run test` across agent-fold, agent-session and scripts — 134 passing, including 7 new cases for the retention script driven against a stubbed `aws`, and 3 pinning the error-signature distinction measured in the browser
- dry-ran the script against a realistic dist layout: keeps everything the build published (including nested `assets/`), deletes only the genuine orphan
- `tsc --noEmit` clean, `just check` OK

**Not exercised against real S3** — there's no way to do that outside a deploy. The logic is covered by the stubbed-CLI tests and the guards above are there precisely because the first real run is in CI.

## Prior art

_not recorded_

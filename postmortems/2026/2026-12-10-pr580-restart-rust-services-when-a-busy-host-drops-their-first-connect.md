---
pr: 580
title: "fix(local-stack): restart Rust services when a busy host drops their first connect"
date: 2026-12-10
area: "local-stack"
crates:
  - "xtask_local"
paths:
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
severity: internal
source: written
---

# fix(local-stack): restart Rust services when a busy host drops their first connect

[#580](https://github.com/macro-inc/macro-internal/pull/580).

## Symptom

`just run_local` failed at "Waiting for backend": Rust services exited on startup with "No route to host" or a Postgres/Redis timeout, and the stack stayed half up.

## Root cause

On a host running several hundred containers, a container's networks can take several seconds to pass traffic after it starts when many start at once. Rust services connect to Postgres and Redis once at startup and exit on failure, and the generated compose gave them no restart policy.

## Fix

The generated local compose gives every Rust service `restart: on-failure:10`, so a failed first connect retries until the network passes traffic.

## How it was found

Reproduced with plain containers: 19 of 20 started together could not reach Postgres on the first try; connectivity arrived 0 to 8 seconds later.

## Prevention

None added: the timing depends on host load and can't be reproduced in a unit test.

## Prior art

None found.

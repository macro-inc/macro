---
pr: 2797
title: "fix(local): running locally audience and env vars"
date: 2026-04-23
area: "local"
crates: []
paths:
  - ".env-local.enc"
  - "infra/stacks/fusionauth-instance/justfile"
  - "justfile"
severity: user-facing
source: enriched
---

# fix(local): running locally audience and env vars

[#2797](https://github.com/macro-inc/macro/pull/2797), merged 2026-04-23.

## Symptom

Running the local stack could leave development authentication settings in the local environment. The local notification ingress queue setting was also missing.

## Root cause

`insert_local_fusionauth_variables` appended four settings and was not automatically invoked by `run_local`.

## Fix

The root `justfile` patches local authentication settings before starting the services. The recipe in `infra/stacks/fusionauth-instance/justfile` replaces existing values in place, covers nine settings, and the local encrypted environment adds the notification queue setting.

## How it was found

_not recorded_

## Prevention

The local environment patch recipe can be rerun without appending another copy of each existing variable.

## Prior art

None found.

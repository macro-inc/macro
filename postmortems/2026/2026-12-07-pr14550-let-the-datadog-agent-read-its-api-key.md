---
pr: 14550
title: "fix(firecracker-host): let the Datadog agent read its API key"
date: 2026-12-07
area: "firecracker-host"
crates:
  - "nix"
paths:
  - "nix/hosts/_nixos/firecracker-host.nix"
  - "docs/runbooks/agent-teammates-prod.md"
  - "docs/guides/firecracker-host-provisioning.md"
severity: internal
source: written
---

# fix(firecracker-host): let the Datadog agent read its API key

[#14550](https://github.com/macro-inc/macro/pull/14550), merged 2026-12-07.

## Symptom

The first production Firecracker host sent no metrics, logs or traces: its
Datadog agent logged `API Key invalid (403 response)` for every payload,
although the key in the file was valid.

## Root cause

`services.datadog-agent` runs as `datadog` and reads `apiKeyFile` in its start
script (`DD_API_KEY=$(head -n 1 <file>)`). The install put the key root-only
(0600) in a root-only directory (`/var/lib/macro`, 0700), so `head` failed
without stopping the script and the agent started with an empty key.

## Fix

`systemd.tmpfiles` rules in the host module make the key's directory
traversable (0711) and the key the agent's (0400) at every boot; the install
commands create the directory 0711. The live host was fixed by hand the same
way.

## How it was found

The launch checklist's post-install check that `firecracker_host.ready` has
production data in Datadog came back empty; the agent's journal showed the
403s, and the agent process's environment had an empty `DD_API_KEY`.

## Prevention

The tmpfiles rules hold the permissions on every boot, and the post-install
Datadog check stays in the launch checklist (step C3).

## Prior art

- [#13387](https://github.com/macro-inc/macro/pull/13387): the same Datadog setup missed production monitoring through a config mismatch (environment name).
- [#7302](https://github.com/macro-inc/macro/pull/7302): a service could not read a mounted secret file and ran without it, silently.
- [#10723](https://github.com/macro-inc/macro/pull/10723): a service identity lacked file access; make access explicit for the identity that runs the service.

---
pr: 10596
title: "fix(infra): replace the computers gateway instance delete-first"
date: 2026-11-13
area: "infra"
crates: []
paths:
  - "infra/stacks/computers-dev-gateway/index.ts"
severity: internal
source: backfilled
---

# fix(infra): replace the computers gateway instance delete-first

[#10596](https://github.com/macro-inc/macro/pull/10596), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

The computers gateway's primary network interface is its own resource, so the
Elastic IP and routes survive an instance replacement. But Pulumi's default
create-before-delete can't attach that interface to a new instance while the
old one holds it. Replacing the instance for #10591 needed a manual
`pulumi destroy --target` before `pulumi up`, and any future user-data change
(such as a new `hostEndpointAddress`) would too.

Previews also showed a spurious `- sourceDestCheck: false` on the instance.
The check belongs to the interface (setting it on the instance conflicts with
`primaryNetworkInterface`), and the instance only reads it back from there.

## Fix

- `deleteBeforeReplace: true` on the gateway instance.
- `ignoreChanges` adds `sourceDestCheck` and `rootBlockDevice.tags`, the two
  read-back fields that kept showing as diffs.
- The dev `pulumi preview` shows no changes (15 unchanged).

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_

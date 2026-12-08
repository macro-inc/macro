---
pr: 13829
title: "fix(macro-box): pin the image runtime to release 3.0.148"
date: 2026-12-04
area: "macro-box"
crates:
  - "macro-box"
paths:
  - "nix/macro-box/image-runtime.json"
  - "postmortems/2026/2026-12-04-pr13829-pin-the-image-runtime-to-release-3-0-148.md"
severity: internal
source: written
---

# fix(macro-box): pin the image runtime to release 3.0.148

[#13829](https://github.com/macro-inc/macro/pull/13829), merged 2026-12-04.

## Symptom

A dev image built from a commit with brain migration 04 booted its teammate on
an older runtime than the image before it. The teammate's migration check
raised nothing, and its spans lost `computer_id` and `agent.runtime.*`.

## Root cause

#13393 made images ship the runtime release that `image-runtime.json` pins
instead of the tree's runtime. A newer release reaches a teammate only through
a release channel's rollout. The pin was 3.0.52, a release from the day
before, and dev had no release channel. An image therefore reverted the
teammate's runtime, and nothing moved it forward again.

## Fix

Pins release 3.0.148, from a commit that contains migration 04 and the runtime
fixes since 3.0.52, with its fields copied from the release record.

## How it was found

The teammate's `agent.migration.check` span raised 0 after the image rolled.
The image's runtime pin and dev's empty `release_channel` table explained it.

## Prevention

Dev gets a default release channel that follows the newest 3.x release, so a
teammate on an old pin moves forward. The PR proposes making the image rollout
take the newest release of the pin's major, so the pin stops going stale.

## Prior art

#13393 introduced the pin.

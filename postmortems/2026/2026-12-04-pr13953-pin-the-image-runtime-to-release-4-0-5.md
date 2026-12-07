---
pr: 13953
title: "fix(macro-box): pin the image runtime to release 4.0.5"
date: 2026-12-04
area: "macro-box"
crates:
  - "macro-box"
paths:
  - "nix/macro-box/image-runtime.json"
  - "postmortems/2026/2026-12-04-pr13953-pin-the-image-runtime-to-release-4-0-5.md"
severity: internal
source: written
---

# fix(macro-box): pin the image runtime to release 4.0.5

[#13953](https://github.com/macro-inc/macro/pull/13953), merged 2026-12-04.

## Symptom

A dev image built after the teammate runtime moved to major 4 still carried
3.0.148. It shipped without brain migration 07, and its runtime was older than
the starter template the harness seeds new teammates from.

## Root cause

The image runtime pin is bumped by hand, and #13898 started a new major. A
release channel follows one major, and the updater refuses a release whose
major differs from the image runtime's. So nothing moved computers built with
the old pin onto 4.x.

## Fix

Pins release 4.0.5, which contains #13863 and #13898, with its fields copied from
the release record.

## How it was found

A new dev teammate ran the image runtime while the channel tried to update it
mid-wake. Comparing the pin with the newest releases showed the major had moved.

## Prevention

The pin keeps going stale while it is bumped by hand. #13829 proposed having the
image rollout take the newest release instead. A follow-up installs the
channel's runtime on a new computer before its agent starts.

## Prior art

#13829 bumped the same pin within major 3.

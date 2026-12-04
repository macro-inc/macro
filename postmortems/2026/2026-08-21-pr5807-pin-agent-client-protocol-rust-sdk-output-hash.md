---
pr: 5807
title: "fix(nix): pin agent-client-protocol rust-sdk output hash"
date: 2026-08-21
area: "nix"
crates: []
paths:
  - "nix-support/root-cargo-output-hashes.nix"
severity: user-facing
source: enriched
---

# fix(nix): pin agent-client-protocol rust-sdk output hash

[#5807](https://github.com/macro-inc/macro/pull/5807), merged 2026-08-21.

## Symptom

Cloud workspace setup could fail while evaluating `local-stack-binaries`, before substituting cached outputs.

## Root cause

The Cargo git dependency `agent-client-protocol` lacked a Nix output hash, so evaluation invoked the host Git HTTPS helper under incompatible Nix libraries.

## Fix

Pin the dependency's output hash in `nix-support/root-cargo-output-hashes.nix`. Evaluation can use the pinned fetch without the host Git fallback.

## How it was found

The PR body records the evaluation failure and a successful `nix eval` with the hash.

## Prevention

No new regression test added.

## Prior art

None found.

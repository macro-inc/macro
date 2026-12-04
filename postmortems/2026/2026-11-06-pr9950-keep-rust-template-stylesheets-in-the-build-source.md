---
pr: 9950
title: "fix(nix): keep Rust template stylesheets in the build source"
date: 2026-11-06
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(nix): keep Rust template stylesheets in the build source

[#9950](https://github.com/macro-inc/macro/pull/9950), merged 2026-11-06.

## Symptom

The agent-harness-service deploy build failed after a template started including a
stylesheet.

## Root cause

The Rust Nix source filter discarded CSS, so the MCP auth proxy's template could not
load `broker_page.css`.

## Fix

`nix/cloud-storage.nix` adds `templateCssFilter` for stylesheets inside Rust crate and
service template directories. That keeps the included stylesheet in the build source.

## How it was found

The deploy build reported that the template `broker_page.css` was missing.

## Prevention

No new regression test added.

## Prior art

- [#8963](https://github.com/macro-inc/macro/pull/8963): Also adds a required build asset type to the Rust Nix source filter.

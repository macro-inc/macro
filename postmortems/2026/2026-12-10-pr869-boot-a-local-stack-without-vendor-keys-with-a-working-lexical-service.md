---
pr: 869
title: "fix(local): boot a local stack without vendor keys, with a working lexical service"
date: 2026-12-10
area: "local"
crates:
  - "integration_catalog"
  - "lexical_service"
paths:
  - "docker/lexical-service.Dockerfile"
severity: internal
source: written
---

# fix(local): boot a local stack without vendor keys, with a working lexical service

[#869](https://github.com/macro-inc/macro-internal/pull/869).

## Symptom

`just run_local` failed at "Setting up the connector catalog" (the catalog
route answered 500) on any machine without Nango, Composio and Connect keys,
and the lexical service container exited at startup.

## Root cause

`compose` handed the catalog store only the ids of sources it built (those
with credentials), and the store fails a read on any `sources` row it
doesn't know; the seed migration names every source. The lexical service is
run as a `bun build` bundle, and css-tree (through `@macro-inc/email-renderer`)
loads its data with a relative `require('../data/patch.json')`, which resolves
against the bundle's path.

## Fix

The bundle keeps `css-tree` external. The catalog half was fixed on main
first by [#945](https://github.com/macro-inc/macro-internal/pull/945) (the
store leaves out rows of sources the process has no handler for), so this
PR dropped its own catalog change when rebased.

## How it was found

Bringing up a local stack with the standard command; the harness and
lexical container logs.

## Prevention

#945's composition test reads the full seed with no hosted source. None for
the bundle: the local stack's startup is what
catches it.

## Prior art

None found for the catalog. Earlier lexical bundle fixes (pr4114, pr4683)
were about the worker's wasm and the Nix shell, not bundled data files.

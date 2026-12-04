---
pr: 7451
title: "fix(nix): keep pptx_engine's fonts and shape definitions in deploy sources"
date: 2026-10-04
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(nix): keep pptx_engine's fonts and shape definitions in deploy sources

[#7451](https://github.com/macro-inc/macro/pull/7451), merged 2026-10-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Deploy builds on `main` have failed since #7440 added `pptx_engine`. That crate embeds its bundled fonts (`fonts/*.ttf`) and preset shape definitions (`assets/preset_shape_definitions.xml`) with `include_bytes!`. The cloud-storage Nix source filter (`nix/cloud-storage.nix`) keeps only Cargo sources plus a list of asset extensions, and `.ttf` and `.xml` weren't on that list. So the files were missing in the sandbox and `pptx_engine` failed to compile:

```
error: couldn't read `crates/pptx_engine/src/../fonts/Carlito-Regular.ttf`: No such file or directory (os error 2)
error: could not compile `pptx_engine` (lib) due to 23 previous errors
```

This adds `ttf` and `xml` to the filter's asset extensions. Both "Deploy on Push" (document-storage-service and other service builds) and "Push local stack binaries" fail on this.

## How it was found

_not recorded_

## Prevention

- Realised the pruned document-storage-service deploy source (`cloud-storage-src-service-document-storage-service`) with the change: `crates/pptx_engine/fonts/*.ttf` and `crates/pptx_engine/assets/preset_shape_definitions.xml` are now present, where the failing build couldn't read them.
- The only `.ttf` and `.xml` files under `crates/` and `services/` are `pptx_engine`'s plus one search fixture, so the filter change pulls in nothing else of note.

## Prior art

_not recorded_

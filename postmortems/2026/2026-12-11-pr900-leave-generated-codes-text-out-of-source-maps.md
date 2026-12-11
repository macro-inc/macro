---
pr: 900
title: "fix(web): leave generated code's text out of source maps"
date: 2026-12-11
area: "web"
crates:
  - "web"
paths:
  - ".agents/rules/web/startup-bundle.md"
  - "apps/web/scripts/startup-chunks.test.ts"
  - "apps/web/vite.base.ts"
severity: ci
source: written
---

# fix(web): leave generated code's text out of source maps

[#900](https://github.com/macro-inc/macro-internal/pull/900).

## Symptom

Every web build on main failed `posthog-source-map-limit`: the startup chunk `api-schemas-1` had a 25,142,856-byte map, over PostHog's 25,000,000-byte limit. Web deploys to dev stopped and every web PR's preview failed to build.

## Root cause

A source map embeds the text of each module it maps. The generated GraphQL client (`graphql.ts`) is a single 19.5 MB module, mostly types, so its chunk's map was that text plus 4.4 MB of mappings. `startupChunks()` cuts parts by compiled code bytes, which leave the types out, and never splits a module, so the client's growth with each GraphQL change pushed its lone part past the limit.

## Fix

`generatedSourcesOutOfMaps()` sets `sourcesContent` to `null` for generated app sources in every emitted map; frames still resolve to file and line. It runs as a post-order `generateBundle` hook, after Vite rebuilds the maps of chunks whose preloads it rewrites, and `posthogSourceMapLimit()` now runs after it, on the maps as shipped. The largest map dropped to 7,108,027 bytes; chunking and preloads are unchanged.

## How it was found

The dev deploy's Build Web App job and PR Web Preview builds failed on the limit check after a GraphQL schema change merged.

## Prevention

`scripts/startup-chunks.test.ts` builds the GraphQL client with the app's production config and requires its map to stay under half the limit, and builds an entry with a lazy import to check that Vite's map rewrite doesn't bring generated text back. `.agents/rules/web/startup-bundle.md` records that maps leave out generated text.

## Prior art

- [#8213](https://github.com/macro-inc/macro/pull/8213) (`postmortems/2026/2026-10-19-pr8213-symbolicate-web-and-native-errors-and-drop.md`): the entry chunk's map crossed the same limit; it split startup chunks and added this check. Same lesson: size by the map, not the code.
- [#10509](https://github.com/macro-inc/macro/pull/10509): introduced `startupChunks()` and `cutIntoParts()`, which cut by compiled code bytes.

# Agent portrait

## What it is

The generated face of an agent teammate (a two-tone gradient, a background
and a pair of eyes) as SVG markup, with its colours, backgrounds and
palettes. Shared by the web app, which draws it on screen and stores it as
the agent's picture, and the teammate runtime, which draws its own face when
asked to change it (`packages/teammate`, `updateMyProfile`).

## Start here

- `src/index.ts`: `portraitFaceMarkup` (inside a 40 by 40 SVG, for the web's
  `GeneratedPortrait`), `portraitBackgroundMarkup` (face or banner) and
  `portraitSvg` (the standalone picture, `PORTRAIT_IMAGE_SIZE` square).

## Scope

- Owns: the drawing and the colour and background lists, which mirror the
  backend's `PortraitColour` and `PortraitBackground` (`crates/agents/team_agents`).
- Not here: Solid components and pickers (`apps/web/src/features/agent-creator`),
  rendering to PNG (each side's own: a canvas in the browser, sharp in the
  teammate).

## Checks

- `bun test` from this directory.

## Gotchas

- Plain TypeScript source with no dependencies, read as source by both the
  web build and the agent image (`nix/macro-box/_agent-runtime.nix` copies
  it beside `@macro-inc/teammate`, and the teammate runtime release watches
  it). Keep it one file with no relative imports, since the two sides
  resolve imports differently.
- The pinned picture in `src/index.test.ts` is every agent's face: change it
  on purpose.

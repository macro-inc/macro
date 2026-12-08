# Agent portrait

An agent teammate's generated face (two-tone gradient, background, eyes) as SVG
markup, with its colours, backgrounds and palettes. The web app draws and
stores it as the agent's picture; the teammate runtime draws its own face when
asked to change it (`packages/teammate`, `updateMyProfile`). Each side renders
PNGs its own way (canvas in the browser, sharp in the teammate).

## Gotchas

- The colour and background lists mirror the backend's `PortraitColour` and
  `PortraitBackground` (`crates/ai/teammates/team_agents`); change both.
- Plain TypeScript source with no dependencies, read as source by both the web
  build and the agent image (`nix/macro-box/_agent-runtime.nix` copies it beside
  `@macro-inc/teammate`, and the teammate runtime release watches it). Keep it
  one file with no relative imports, since the two sides resolve imports
  differently.
- The pinned picture in `src/index.test.ts` is every agent's face: change it on
  purpose.

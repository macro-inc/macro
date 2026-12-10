# docs

Customer-facing reference for feature pages and `macro.com/docs`, built and styled by
`apps/marketing` (`src/features/documentation`). Keep one content source here; never
duplicate guides in the website.

## Recipes

- Navigation is `docs.json`; pages are MDX with YAML frontmatter. `README.md` covers
  publication and the ordered host cutover.
- Rename, move or remove a page or heading: update app links to
  `https://docs.macro.com/<page>#<heading>` in the same change.
- Consolidate a page: keep its useful details, add permanent redirects to `docs.json` and
  `apps/marketing/seo/page-redirects.json`, and run the redirect check.

## Checks

From `apps/marketing`: `bun run dev` (preview at `/docs`); `bun run build` (validates MDX,
links, assets and prerendered pages); `bun run check:docs-redirects`.

## Gotchas

- Feature guides render in the feature page's expandable reference section; never publish
  a duplicate standalone page.
- Keep the Main benefits navigation in order: Company graph, AI tagging, Automatic
  permissions, Workspace events, Unified search. Keep guide URLs when renaming them.
- Retired pages stay unpublished with redirects: the MCP tool reference → MCP setup, the
  billing guide → `/pricing`, the web keyboard shortcut guide → Support.
- Document only the hosted product (self-hosting only briefly in Security); no internal
  tooling, infrastructure, unreleased features or placeholder pages.
- CRM merge guidance keeps company history on the kept company and person history on
  the kept person once record Activity reaches customers (until then the page leaves
  merge history out); viewing a record does not grant access to private properties.
- Keep Security brief: the three badges (`SecurityBadges`), a link to
  `https://security.macro.com`, and the reporting and self-hosting contacts.

## Style

- Terminology: **Block** per the `customer-docs` skill; **gate** for a form's conditional
  answer check; **@mention**, **channel**, **agent**, **workspace**, **personal memory**
  and **team memory**; **Signal** and **Noise** capitalized; third-party names as their
  owners write them.
- Active voice, second person, one idea per sentence, sentence-case headings.
- Bold UI elements, code-format files, commands and paths, and `<kbd>` for keys.
- Tutorial videos embed from `https://macro.com/video/tutorials/<id>.mp4` with
  `<id>-poster.jpg`, published from `apps/marketing/public/video/tutorials/`.
- Illustrate with `<GuideGraphic kind="…" label="…" />` from the registered feature-page
  scenes, never product screenshots; existing external-service captures and diagrams may
  stay.

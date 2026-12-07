---
pr: 14418
title: "fix(command): let Command K's format bar take clicks and keep a reopened search"
date: 2026-12-06
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/universal-input/browser-test/command-drafts.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/components/draft-editor.tsx"
  - "apps/web/src/features/universal-input/context/telemetry.ts"
  - "apps/web/src/features/universal-input/core/input.ts"
  - "apps/web/src/features/universal-input/primitives/universal-input.test.ts"
  - "apps/web/src/features/universal-input/primitives/universal-input.ts"
  - "apps/web/src/features/universal-input/telemetry.test.ts"
  - "apps/web/src/features/universal-input/telemetry.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/types.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingFormatMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingLinkMenu.tsx"
  - "apps/web/src/lib/i18n/locales/en/markdown-editor.ts"
  - "docs/agent-guide/navigation.md"
  - "postmortems/2026/2026-12-06-pr14418-command-k-format-bar-clicks-and-kept-search-for.md"
severity: user-facing
source: written
---

# fix(command): let Command K's format bar take clicks and keep a reopened search

[#14418](https://github.com/macro-inc/macro/pull/14418).

## Symptom

Two problems in Command K's composer:
- Selecting text showed the format bar, but clicking Bold, Italic, the **More** menu or the text style menu did nothing. Only keyboard shortcuts formatted the text. Once the bar took clicks, its Link button opened a link editor whose URL field still took none.
- Reopening Command K on a kept search draft, such as "search messages from a teammate about budget", briefly showed the whole sentence in **Search for**. It settled back to the extracted query once extraction answered again.

## Root cause

- **Clicks:** the composer's editor passed no portal scope, so the format bar mounted on `document.body`. Command K is a modal Kobalte dialog, which sets `pointer-events: none` on `body` and gives pointer events back only to its own layers. The bar drew above the dialog but took no pointer events. Every other editor inside Command K already passed `portalScope="local"`.
- **Link editor:** `FloatingLinkMenu` ignores `portalScope`. It mounts its editor in the containing block, or on `body` outside one, so in Command K it landed on `body` too.
- **Escape in the link editor:** once the editor took clicks, Escape in its URL field closed Command K. Focus there sits outside every hotkey scope, so the composer's Escape handler, which offers the key to its open menu first, never ran. The link editor's own handler listens on `window` and ran after the dialog had closed.
- **Reopen:** the draft kept the fields extraction filled in, but not the fact that inference had run for it. On mount, the controller started at a new revision with no classification or extraction recorded. Its startup `seed()` rewrote every field the person had not edited with ones read locally from the text, then queued classification and extraction again. **Search for** showed the local reading, the whole sentence, until the new extraction arrived.

## Fix

- **Clicks:** `DraftEditor` passes `portalScope="local"`. The format bar and the composer's other inline menus mount in the dialog's `.portal-scope` element, outside its clipping wrappers, and take clicks. The bar's **More** and text style menus are Kobalte layers, so they take clicks too.
- **Link editor:** editors take an opt-in `linkMenuPortalScope`, which `MarkdownShell` passes to `FloatingLinkMenu`, and `DraftEditor` sets it to `local`. Other hosts keep the block placement; following `portalScope` everywhere would move link editors in surfaces this fix does not cover.
- **Escape in the link editor:** its element handles Escape while it is open, marks it handled and stops it, so a dialog around it leaves the key alone. It closes back to the format bar, and the next Escapes close the bar, then Command K.
- **Reopen:**
  - The draft carries `inferred`: the classification scores, and the extracted type with the fields extraction suggested.
  - Each is recorded only when it applies to the draft as it stands. Any change drops both, except a search's formatting-only change, which keeps the fields too.
  - On mount, the controller restores what `inferred` holds, so `seed()` leaves the fields alone and only a missing step is queued. A draft closed before inference finished infers again, and a classification landing on a restored extraction does not queue it again.
  - A failed extraction drops what extraction had recorded, so the draft extracts again when it is brought back.
  - A draft brought back with all the inference it needs reports its fields ready at once; its trace carries `input.restored_inference`, so those near-zero latencies stay apart from fresh inference.

## How it was found

Both were seen while verifying #13783 on its preview and compared with main, in the Command K composer as a test account.

## Prevention

- A browser test in `command-drafts.browser.e2e.ts` clicks Bold, then **More** and Strikethrough, presses Escape, then picks Quote from the text style menu. It checks each format applies, that Escape closes only the open menu, and that Command K stays open. It fails on main: the Bold click never lands.
- A browser test selects the composer's text, clicks the bar's Link button, clicks the URL field and links the text. Without the local link editor, the page behind Command K takes the click.
- A browser test presses Escape in the URL field: the link editor closes, then the format bar, then Command K. Without the link editor's own Escape handling, the first Escape closes Command K.
- A browser test reopens a search and records every value **Search for** shows. It must show only the extracted query and send no classification or extraction request; on main it first shows the filters followed by the whole sentence.
- Unit tests:
  - a brought-back draft keeps its type, fields and scores and asks for no inference until its words change (fails on main);
  - a draft restored with its extraction but not its classification classifies without extracting again;
  - a draft closed before inference finished infers again, and one whose extraction failed extracts again.

## Prior art

- [#728](https://github.com/macro-inc/macro/pull/728) and [#1692](https://github.com/macro-inc/macro/pull/1692): a dialog's content carries `portal-scope`, and controls inside it pass `portalScope="local"`; without it, their portals land on `body`. This composer was the one editor in Command K that missed it.
- [#2741](https://github.com/macro-inc/macro/pull/2741): the scope belongs to the host. `DraftEditor` is only hosted by Command K, and outside a `.portal-scope` element a local portal still falls back to `body`.
- [#3595](https://github.com/macro-inc/macro/pull/3595): a dropdown resolved against a nearby `portal-scope` element, in a dialog made a stacking context with `isolate`, as Command K's is.
- [#12881](https://github.com/macro-inc/macro/pull/12881): a person **Search for** holds stays in the draft's fields (`searchHeld`), so keeping the fields on reopen keeps the hold.
- [#4089](https://github.com/macro-inc/macro/pull/4089): restored search text has to come from the saved state, not from a recomputation on mount.
- [#13765](https://github.com/macro-inc/macro/pull/13765): a reopened Command K draft keeps the format bar closed until the person changes the selection; restoring more of the draft here leaves that rule alone.
- [#13783](https://github.com/macro-inc/macro/pull/13783): in the composer, Escape first closes the editor's open menu and only then Command K. The link editor sat outside the scope that offers Escape to the menu, so it needed its own handling to follow that order.

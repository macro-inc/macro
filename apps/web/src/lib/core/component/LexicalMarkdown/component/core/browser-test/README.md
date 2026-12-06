# Channel preview browser regression

From `apps/web`, run:

```sh
bunx playwright test --config src/lib/core/component/LexicalMarkdown/component/core/browser-test/playwright.config.ts
```

Install Playwright Chromium first, or set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH`
to an existing Chromium/Chrome executable. `MARKDOWN_PREVIEW_TEST_PORT` overrides
port 3005; the harness owns and stops its Vite server.

The fixture mounts the production wide/narrow channel row content and Home card
layouts over synthetic data. It blocks hosted API traffic. Desktop, tablet touch,
and phone touch checks verify the browser's native accessibility tree, pointer
activation of the owning row, Tab navigation, and interactive conversation links
and mentions. DOM-derived ARIA snapshots do not model `inert`, so accessibility
assertions use Chromium's native CDP tree. This is component integration coverage,
not authenticated app navigation or a VoiceOver session.

Screenshots from the verified fixture: [desktop](proof/desktop.png) and
[phone](proof/mobile.png).

## Message links

`links.browser.e2e.ts` mounts the production Markdown parser, renderer, composer,
and link menu over the original App Store message. It checks pointer/keyboard
navigation, encoded URLs, Markdown punctuation, literal code, and Remove link →
save → reopen on desktop, tablet touch, and phone touch. It also checks that a
saved link whose URL a link may not open (see `isAllowedLinkUrl` in
`packages/lexical-core`) stays text in the renderer, the composer and a resave,
and that clicking or tapping it opens nothing. Network requests outside
the local fixture are intercepted. Run just this case by adding
`links.browser.e2e.ts` to the command above.

Screenshots: [desktop](proof/autolinks-desktop.png) and
[phone](proof/autolinks-mobile.png).

## User mentions

`user-mentions.browser.e2e.ts` checks ID-only user mentions in the production
renderer and composer, including name lookup success/failure and save/reopen,
on desktop, tablet, and phone.

## Ordered list start

`lists.browser.e2e.ts` types `6.` then Enter in the production channel
composer. The list must start at 6 in the draft and after save.

Screenshot: [desktop](proof/ordered-list-start.png).

## Message quotes

`quotes.browser.e2e.ts` selects three paragraphs backward and applies Quote
through the real floating toolbar on desktop/tablet and the composer format
ribbon on phones. It checks the first paragraph's quote styling and the saved
message. Run just this case by adding `quotes.browser.e2e.ts` to the command above.
It also creates a quote with `> ` and pastes multiple paragraphs from plain text,
HTML, and Lexical clipboards, both into an empty quote and over selected text.
All pasted paragraphs stay quoted, inline formatting and surrounding text survive,
and typing at the paste caret and saving keep the quote formatting.
Replacing adjacent quotes also preserves quoting, while ranges containing
unquoted paragraphs retain normal paste behavior.

Screenshots: [desktop](proof/quotes-desktop.png), [phone](proof/quotes-mobile.png),
and [multi-paragraph paste](proof/quote-paste.png).

## Date chips

`date-chips.browser.e2e.ts` renders a whole-day chip (`"date":"2026-09-24"`)
and a timed chip in `America/Los_Angeles` at 1:03 PM that day, and checks both
read Today. A bare date read as UTC midnight shows Yesterday west of
Greenwich. Run just this case by adding `date-chips.browser.e2e.ts` to the
command above.

## Images in lists

`list-images.browser.e2e.ts` mounts the production Markdown editor with media
and file drop over a numbered list. It inserts an image from an item, from the
empty item Enter leaves (the image joins the item above, and a second Enter
leaves the list), presses Enter after an item with an image, and drops a file on
an item. It checks that the list stays one list with continuous numbering, that
images align with their item's text, and that the saved Markdown indents each
image under its item and renders back as one list, on desktop, tablet touch, and
phone touch. Run just this case by adding `list-images.browser.e2e.ts` to the
command above.

## SVG code previews

`svg-preview.browser.e2e.ts` previews an `svg` code block in a message
(`StaticMarkdown`, preview turned on by the reader) and in a document saved with
its preview on (`MarkdownShell`, which opens previewed). The SVG carries inline
handlers on the root, an image, an animation, and HTML inside a
`foreignObject`; the preview must draw it as an `<img>` at its own size and run
none of them. A second case checks that an icon drawn in `currentColor` takes
the text colour around the preview, as it did inline. Run just this case by
adding `svg-preview.browser.e2e.ts` to the command above. On a machine with
many network interfaces, run under `bwrap --dev-bind / / --unshare-net`, as
`apps/web/AGENTS.md` explains.

## Prompt blocks

`prompt-blocks.browser.e2e.ts` renders a sent ```` ```prompt ```` message
(`StaticMarkdown`), the same message in an email body (`promptBlocks={false}`),
a document editor that allows prompt blocks, and an email composer that does
not. It checks that the message card's picker starts on Auto, that **Run**
opens the confirmation with the whole prompt, that **Cancel** starts nothing
and **Proceed** opens one agent split (a recording split manager stands in for
the layout), that email shows the fence as code, that a code block's type menu
offers **Executable prompt** only in the document editor, and, with a hardware
keyboard, that `/prompt` turns a line into a prompt block. Hosted traffic is
blocked, so the roster holds only first-party agents and starting the session
fails after the split opens. Run just this case by adding
`prompt-blocks.browser.e2e.ts` to the command above.

## Caret after a quick tap

`caret.browser.e2e.ts` mounts a message composer (`MarkdownShell`) with padding
and taps into a typed two-line draft with the press and release sent together
(`quick-tap.ts`), as a trackpad tap-to-click or a quick touch tap arrives, then
types and checks where the text landed. A click that reached the shell before
Lexical had read the browser's selectionchange used to re-focus the editor and
write the previous caret back. A tap on the padding must still focus the
composer on desktop and tablet. Phones never re-focus the composer on a tap,
so the phone run only checks that the tap lands. Other suites import
`quick-tap.ts` for the same check (Universal Input's email body).

## Slash menu

`slash-menu.browser.e2e.ts` mounts a document editor and checks the slash
menu with a hardware keyboard. A pointer resting where a later result appears
must not take the selection: after the menu opens or filters, Enter runs the
first result, and only a moving pointer selects a row. It also checks the
section labels and arrow-key order, the word-start filter, that Enter runs
only a row of the query on screen and a fresh slash starts unfiltered, the
menu's height and upward flip near the bottom of the viewport, Heading 4 from
the menu and from `####`, and that Date inserts today's mention with its
picker open. The fixture also runs the empty-line hint: only the focused
empty line shows it, without moving, and the first key, a blur or text hides
it. Run just this suite by
adding `slash-menu.browser.e2e.ts` to the command above. On a busy machine the
first test after Vite starts can time out while the dev server warms up; rerun
it before reading anything into that.

# Channel composer browser regressions

From `apps/web`, run:

```sh
bunx playwright test --config src/features/channel/Input/browser-test/playwright.config.ts
```

Install Playwright Chromium first, or set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH`
to an existing Chromium/Chrome executable. `CHANNEL_DRAFT_TEST_PORT` overrides
port 3006; the harness owns and stops its Vite server.

The fixture mounts the production `ChannelInput` over the app shell's providers
and blocks hosted API traffic, so it needs no backend. It types a draft with a
blank line, unmounts the composer and mounts it again over the persisted draft,
which is the round trip through internal markdown that used to drop every blank
line.

The line-break regression sends a draft into the renderer channel messages use
and compares the message's rendered line spacing with the draft's. The composer
used to flatten its paragraphs, so lines the draft showed together were spaced
out on send.

The two-tab regression (`draft.html?tabs`) mounts the channel twice at once, as
two desktop tabs on it do. Text typed in either, and a file attached in one and
removed in the other, show in both; the draft comes back once after a reload,
and a send from one clears both. Each composer used to keep its own copy, so
the one typed in last overwrote the other.

The send regression checks desktop and phone: a pending send clears the editor,
a rejected send restores its draft, and a rejection preserves a newer draft
typed while delivery was pending. The fixture controls completion locally.

The formatting regression mounts the production message editor on 320px and
390px touch screens. It selects part of a draft before opening the add drawer,
opens the ribbon, removes strikethrough only from that selection, hides the
ribbon, and saves the edit. It also checks that tapping ribbon padding keeps
editor focus and the selection, and that the last control stays reachable
without widening the composer.

The long-mention regression (`draft.html?collapsible`) pastes a link to a
document with a long name, which becomes a mention filling a phone's one-line
pill, dismisses the keyboard, and taps the mention and the text before it:
each tap opens the composer with the caret in it. Mention chips turn pointer
events back on and stop the click, so the pill used to stay shut under a tap
on the chip.

The code-paste regression types three backticks to open a code block in the
production composer and pastes a Macro link, then Markdown. Both land as literal
code text: the link used to become a mention the code block dropped, and the
Markdown used to lose its syntax.

The CRM mention regression uses the real menu and contact query with controlled
pages. It selects a CRM contact whose email also belongs to a Macro user,
verifies the stored contact link, and pages CRM results on desktop and phone.

The attach regression taps the add drawer's Attach files on a phone. A phone
browser opens the file picker within the tap. With the iOS app's Tauri bridge
stubbed and its photo library picker failing, the composer opens no picker by
itself, since WKWebView ignores a file input click once the native round trip
has outlived the tap. It shows a toast whose Choose files button opens the
picker instead. On desktop, the add menu's Attach files narrows the picker to
the channel's file types in a browser and leaves it unfiltered in the desktop
app (Tauri bridge stubbed as macOS), where a filtered picker attached nothing.

The caret regression taps into a typed draft and into one restored from
storage, at mid-word, other-line and line-start positions, with the press and
release sent together as a trackpad tap-to-click arrives, and types there. The
click used to reach the editor before it had read the new caret, and
re-focusing the editor put the old caret back, so the click was lost. A click
just outside the text must still focus the composer.

The mention-ranking fixture also mounts document discussion composers over a
bounded virtual 100k contact source. Desktop/phone cases verify lazy activation,
replaceable pages and scroll reset, a late-directory match, insertion, and an
explicit empty scope that offers agents without falling back to the directory.
Each scenario uses its own draft persistence key. The real configured editor,
MarkdownShell, mention hook and menu run together; this catches dropped window
transforms that isolated source tests cannot. Channel/CRM scope and agent rollout
behavior also have unit coverage.

The software-keyboard mention regression (`people-ranking.browser.e2e.ts`)
types `Hi @al` the way Android keyboards commit keys, as text with no keydown
naming the symbol, picks a person and types on. The `@` search used to open
with the caret left before it: the browser fixes `beforeinput`'s target range
before the search opens, and Lexical put the `@` and the caret at that range,
so the name went into the text and stayed beside the chosen mention.
`registerInlineMenuTrigger` now takes that `beforeinput` itself, for every
inline menu symbol.

The same file replays what Android keyboards do after a person is picked. A
keyboard that composes words is still composing the search term when the
mention replaces it, and composes the next word right after the chip (the
events an Android emulator recorded); the composition used to outlive the
search and drop the next word's first letter. The keyboard reads chip labels
as text, so the test also checks each chip in an editable composer is flanked
by images, which the browser reads to the keyboard as word breaks: with the
caret touching `@Alina`, keyboards recomposed the label with the next word and
typed the name again (`@AlinaAlinaok`). A last case puts the caret inside a
chip's label, as Gboard's space bar does, and deletes the label's last letter
with a `beforeinput` the way AOSP keyboards do: typing must land beside the
chip, and the deletion must remove the whole chip.

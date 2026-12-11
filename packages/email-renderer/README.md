# Email renderer

This package owns rendering an individual HTML or plaintext email body. It has no
Solid, application, thread, block, query, authentication, or transport dependency.

There are three entry points:

- `@macro-inc/email-renderer`: deterministic HTML/CSS preparation, quote and
  signature selection, and serializable output. It runs in Node without DOM APIs.
- `@macro-inc/email-renderer/browser`: Shadow DOM mounting, computed color
  adaptation, font normalization, wide-content scrolling or reflow, image visibility, and
  cleanup.
  It requires a browser, but no framework.
- `@macro-inc/email-renderer/signature`: only the signature and quote
  detection rules below, without the CSS parser. Bundled services such as
  `lexical-service` import this one.

The core and `signature` entry points export `HtmlTree`, `isSignature`, `isHidden`,
`isQuoteContainer`, `signatureDelimiterIndex`, and `outlookHistoryIndex` so
display-only features and services can reuse the renderer's exclusions without
duplicating provider markers.
Pass `false` as `isQuoteContainer`'s third argument to keep ordinary unmarked blockquotes.
The two `…Index` rules cover a run of siblings: each scans a parent's children
and returns the index of the first `--` delimiter or Outlook reply header, or -1.
That child and every later sibling are signature or quoted history.

```ts
import { prepareEmailBody } from '@macro-inc/email-renderer';
import { mountEmailBody } from '@macro-inc/email-renderer/browser';

const body = prepareEmailBody(
  { html, replylessHtml, text },
  { images: { remote: 'block' } }
);
const options = {
  theme: {
    inkL: 0.2, inkC: 0, inkH: 0, panelL: 0.98,
    accentL: 0.5, accentC: 0.15, accentH: 250,
  },
  adaptColors: !body.hasTable,
  normalizeFonts: false,
};
const renderer = mountEmailBody(host, body, options);
renderer.setExpanded(false);
renderer.update(prepareEmailBody({ html }, { showQuotedContent: true }), options);
renderer.dispose();
```

## Responsibility and dependency rules

`src/core` may import other core modules and the pinned HTML/CSS parsers. It must
not import the browser entry point or read ambient theme, origin, flags, time,
network, or storage. Its TypeScript configuration excludes DOM libraries; its
tests use the Node environment. The package's import-boundary test checks every
production import and re-export, including literal dynamic imports.
These Node tests also run in the web app's default Vitest project list, including
the existing CI job. A regression test compiles core without DOM libraries, so
the framework boundary is checked during the ordinary frontend test run.

`src/browser` consumes prepared content. Only pass output from `prepareEmailBody`
to `mountEmailBody` or `update`; prepared HTML is a trusted intermediate value,
not another untrusted input boundary. The browser layer owns one host's shadow
tree and all listeners, resize observers, and resource lifetimes it starts.
The host can be attached before mounting or inserted later by the framework.
Color preparation waits until it is connected and runs once per content update;
resizes and image loads then only refresh overflow. A microtask handles synchronous
insertion, and ResizeObserver handles later attachment without polling. Color
preparation does not depend on animation frames being scheduled.

`update` replaces the current content and aborts its resource generation. It
restarts color processing from the original prepared HTML, so toggling themes
does not accumulate transformations. `setExpanded(false)` hides images and applies
a three-line CSS text clamp inside its containment boundary. Tables and other
atomic layouts may remain taller; this is not a fixed-height preview. Expansion
removes the text clamp, keeps designed email at its native size, and gives any
remaining wide canvas horizontal overflow. With `reflowWideContent` (the app's
touch devices), a body wider than its host at native size is reflowed to the
host instead: fixed table widths and minimum widths are dropped, every box is
capped at its container, no-wrap text wraps, and words break at the box edge
(links anywhere), at the sender's type size. Percentage-width tables are kept
and a sender's pixel or percentage `max-width` still applies, capped at its
container (images, quotes and code keep their usual cap). A body that fits
keeps its native layout, and a host widened enough for the native layout gets
it back.
Nothing is scaled down. These toggles preserve content and
resource identity. `dispose` is idempotent, aborts work, disconnects observers,
removes listeners, and empties the shadow tree. Updating a disposed
renderer does nothing. Mount a new instance into a new host.

The host supplies `resolveImages(root, lifetime)` for authenticated or CID image
resolution, and optionally `prepareLinks(container)` for application navigation.
An asynchronous adapter must check `lifetime.signal.aborted` after each await
before mutating nodes. Register owned blob URLs or other handles through
`lifetime.onDispose`; registration after disposal releases them immediately.
Handle an image failure in the adapter or supply `onResourceError` for reporting.
There is no implicit fetch client or native-platform detection in this package.

## Content policy

- Nonempty HTML takes precedence over plaintext. Plaintext is escaped and rendered
  literally with preserved line breaks when using this package directly. The
  application's plaintext fallback retains its existing Markdown renderer.
- Prefer supplied replyless HTML. If absent/empty, derive it by removing the
  first recognized `.macro_quote`; otherwise show the full body. Missing
  generated replyless data must never blank a valid HTML message.
- Collapse the sender's recognized signature (Gmail, Macro, Outlook, Apple Mail
  on iOS and Thunderbird markers; `core/signature.ts`) and trailing breaks by
  default, but not one inside a quoted message or one that holds the whole
  message.
  `showQuotedContent` restores the original body, signature, and trailing breaks.
  `showFullContent` chooses the full body while retaining signature trimming.
- Parse with parse5 before DOM insertion. Drop active/embedded markup, form
  controls, handlers, dangerous URL schemes, and application-sensitive attributes.
  Excessive nesting is flattened before serialization to bound tree depth while
  preserving readable content. Excessively deep containers are unwrapped, so
  their wrapper styles and layout relationships are not preserved.
  CSS is parsed with css-tree. Drop imports, external fonts, animations, host
  selectors, and unparsed/unsupported constructs. Recover at declaration or rule
  boundaries: a malformed declaration must not erase unrelated valid styling.
  Keep supported grouping rules, custom-property names, values, and fallbacks.
  The normal browser cascade, including inherited variables, still applies.
  Reader preparation keeps the sender's `prefers-color-scheme` media rules;
  mounting evaluates them against the app theme, not the operating system
  (`applySenderColorScheme`), wherever they appear. Shared sanitization used by
  replies/forwards preserves safe theme rules; display policy must not modify
  outgoing quoted HTML. Shared sanitization also
  preserves inert `data-*` metadata needed to reimport authored quotes into the
  editor (mentions, indentation and scaled media). Reader preparation strips
  those attributes before mounting; active markup and event handlers are removed
  in both paths. Encoded `data-html` is excluded because the editor interprets it
  as HTML rather than inert metadata; sanitized child markup remains available.
- `images.remote` is explicit and defaults to `allow` for existing reader behavior.
  `block` removes remote image references from HTML and CSS before insertion.
  CID references and base64 raster images remain supported. Relative URLs retain
  their original spelling and resolve in the browser; protocol-relative URLs
  normalize to HTTPS. Safe navigation includes image-map areas and CID links.
  `srcset` and SVG data images are excluded. CSS image-set is supported with the
  default allow policy. The stricter opt-in block policy excludes image-set and
  declarations using `var()`, whose resolved values could hide resource URLs;
  it can therefore change sender styling. `proxyUrl` rewrites
  HTTP(S) `img[src]` images to the supplied endpoint, matching the native
  authenticated-image adapter. CSS URLs and HTML background attributes follow
  the same allow/block policy but keep direct URLs; authenticated backgrounds
  are not supported by that native adapter. Escaped CSS URL functions that the
  parser cannot normalize as URL nodes are excluded. `hiddenUrlPrefixes` drops
  matching HTTP(S) `img[src]` values before proxying. The app passes Macro's
  read-receipt pixel URLs for every quoted reply or forward, and in the reader
  for every copy except one a recipient received, so only a recipient's view
  counts as an open.
- Links open with `target="_blank"` and `rel="noopener noreferrer"`; the host
  may intercept mailto links. Shadow containment bounds layout and paint. It is
  not an iframe security boundary; sanitization remains essential.
- The app decides when to adapt colors and normalize fonts. Its current policy
  adapts personal/table-less email and preserves designed newsletters on a white
  background. `hasTable` (and the browser's `hasLayoutTable`) ignores tables
  inside a recognized signature, including one Outlook quoted, and a narrow
  table after all of the message's visible text: an unmarked signature such as
  classic Outlook's or a pasted signature card. A table is narrow when neither
  it nor a table or cell inside it declares a width of 480px or more (or the
  table 90% or more), and it holds no more text than a signature. The
  exception never applies inside a quoted message or when a style sheet rule
  sizes anything 480px or wider (media query conditions don't count). These unmarked tables are never collapsed. Sender
  classification and Macro-specific rendering stay in the app.
- In a dark theme, an email whose dark-scheme rules paint a background is
  shown in that dark design and adapted for contrast, never on the white
  panel. Dark rules that paint no background (a link color, say) apply only
  when the email is adapted; the white panel gets the sender's light rules.
  The backend sanitizer drops `<meta>`, so a `color-scheme` meta tag alone is
  not a signal.
- Selected text on the white panel uses the system selection colors
  (`Highlight` / `HighlightText`), not a host page's inherited `::selection`
  tint, which follows the host theme and can vanish on the panel. Adapted
  email keeps the host tint.
- Color adaptation removes light background colors and light gradients that sit
  on no other background, and recolors text for the theme. It keeps colored
  backgrounds and background images, and leaves text on any remaining
  background in the sender's colors.

The app sends ordinary HTML through this package. Plaintext and Macro Markdown
retain the app's existing Markdown renderer, including document mentions and
other app semantics. Those paths do not start an invisible HTML renderer or its
resources. This package does not render a thread, message header, attachments
list, editor, reply composer, or quote-expansion button.

## Verification and fixture viewer

From this directory in the repository's Nix shell:

```sh
bun run test
bun run type-check
bun run lint
bun run test:browser
bun run viewer
```

The viewer is a vanilla TypeScript/Vite page with fixture, theme, width, quote,
and expansion controls. It calls the same `prepareEmailBody` and `mountEmailBody`
exports as production. It requires no backend or account. Fixtures live under
`tests/fixtures`; use synthetic or redacted messages. Remote resources are blocked
by preparation, and screenshot tests assert that no external requests occurred.
Fixtures can set `adaptColors` and `normalizeFonts` to exercise personal-message
policy, including calendar invitations that contain tables, and
`reflowWideContent` for the phone fixtures. Without an override,
the viewer preserves table email on white and adapts table-less email.
Inter is loaded locally. The browser suite covers actual CSS/layout, resource
replacement, late cleanup, error handling, theme round trips, and image visibility.
It also constructs detached hosts, inserts them after the initial frames have
elapsed, and verifies that theme colors are applied once after attachment. A
separate test pauses animation frames to ensure color preparation still runs.

From the repository root, `just test-email-rendering` runs both the Node and
Chromium suites. `just test-email-rendering-update` regenerates visual baselines;
inspect changed images before committing them. Screenshots use a zero differing
pixel budget, so update and compare with the same Chromium, Linux environment,
and fonts. Other OS/font/browser builds need their own comparison environment.
These tests do not establish native iOS/Tauri behavior or provider delivery.
The Chromium suite starts its own viewer on port 24821 and fails if that port is
occupied; it never silently reuses another worktree's server. The interactive
viewer uses Vite's normal development port.

Prepared output is deterministic for the same input, policy, and parser versions.
Pixel output also depends on browser version, fonts, viewport, loaded resources,
and theme. Keep those controlled in visual tests; do not claim universal pixel
determinism from a pure preparation function.

# Native offline E2E (Linux)

For Apple scene lifecycle and deep-link coverage, see the
[iOS simulator smoke tests](ios/README.md).

Automates the **real desktop Tauri application** using WebdriverIO →
`tauri-driver` → WebKitWebDriver. No Chromium, mock IPC, WASM cache substitute,
or production test hooks.

## Run

From the repository root:

```sh
nix develop .#tauri-e2e
bun install --frozen-lockfile
\cd apps/web
bun run native:e2e:build       # pinned driver, required WASM assets, native binary
bun run native:e2e:smoke       # verify environment/backfill/native transport
bun run native:e2e            # includes the offline filter regression
```

First build downloads/compiles Rust dependencies. Subsequent builds are incremental.
Rebuild after native code or `tauri.e2e.conf.json` changes; frontend changes are
served directly by Vite. The build temporarily sets the existing ignored
`.macro-tauri-env` marker to development and restores it on exit. Do not run a
normal Tauri build concurrently with this preparation step.

The binary, driver and build caches live under `apps/web/tauri/target/e2e/`.
The helper WASM builds respect an explicit `CARGO_TARGET_DIR`; otherwise their
build cache is isolated there too. No database, migrations, credentials, dev
account, Docker, sudo, or local backend stack is required.

### Expected result

Both suites must pass. Both resize the window to 400px wide while online and
expect every Email list header control, Search included, inside the header,
then restore the size and expect the view options (the reading pane toggle) back.
They then open two more splits beside Email, resize the window to 1000px and
900px wide (a third each), expect the same, and close the splits again.
They then open Tasks, narrow the window from 520px to 400px and expect every
Tasks list header control, New and Search included, inside the header, then
restore the size and expect the layout switch and Group by back.
They then open Drive, narrow the window from 440px to 320px and expect every
Drive list header control, New and Search included, inside the header, then
restore the size and expect Filter and Sort back.
They then open Companies, narrow the window from 520px to 320px and expect every
Companies list header control, Create CRM record and Search included, inside the
header, then restore the size and expect Views back.
They then open Home and expect its composer's Auto, Chat and Code switch to
show each name in full, inside the switch, at 420px, 400px, 360px and 320px
and at the restored size.
They then open Calendar and expect its header controls, Search events included
(a field at the default size, a button in a narrow pane), inside the header and
uncovered at the default size, at 440px, 400px, 360px and 320px (where Search
wraps onto its own row, where it is also opened and must leave the other
controls in view) and at the restored size.
The full suite checks native Soup predicate evaluation via
`graphql_cache_entity_filter`, including filter combinations never fetched online,
then reloads the webview with the API still down and expects All mail to render
from the native cache (identity comes from the persisted user-info query), with
the rail avatar still showing the user's initials (`OF`), not the email's first
letter, and Settings > Account still showing the first and last name (from the
persisted own-name query), not empty fields.
Neither IPC nor cache results are replaced. Establish a passing smoke run first
when diagnosing an environment/startup failure.

## What is real and what is a fixture?

Real: app navigation and filter controls, service clients/native HTTP, urql,
`useSoupBackfills`/checkpointing, GraphQL normalization, Tauri IPC, and the
file-backed native Turso cache.

Fixtures replace the **remote services**, not the client cache. `fixtures/server.ts`
serves the normal `/dss/items/soup/graphql` path, executes the app's generated
queries against `static_assets/schema.graphql`, and returns two pages each of
signal and noise Mail metadata. Metadata requests must carry a recency cutoff,
but fixture timestamps are fixed, so the server does not apply it. Projection
capsules reuse the existing Rust-encoded fixtures.
The runner starts from a fresh profile, so it first leaves the login hint
(`localStorage['macro:login']`) and reloads: the app checks identity only when a
hint exists (`user-info-gate.ts`), and reads it once at startup. Unrelated
app-chrome reads (billing, language, system status, routines, MCP connections,
calendars, forms, harnesses, saved views, work feed, contacts) return explicit
empty resources, in `fixtures/bootstrap.ts` and as empty `GraphqlUser` fields in
`fixtures/server.ts`. Calendar occurrences, read from the cache and over REST
(`GET /dss/calendar-events`) when the cache cannot answer in time, list no events.
The running-timer read (`user.timeTracking`) gets no timer
and the current server clock. The fixture user joined no channels, so the channel
backfill lane (`SoupChannelDirectoryBackfill`) and the directory's network
fallback (`ChannelDirectoryPage`) read an empty directory. The fixture user owns
and has viewed nothing, so one-shot preview lists (`SoupPreviewPage`: quick-access
skills, snippets, initiatives, recently viewed) read no items; a preview that asks
for a Mail view fails. Unexpected requests,
unknown cursors and GraphQL validation errors are recorded and fail the smoke
suite; nothing forwards to hosted services. This does not test the Rust HTTP
server's authorization, SQL, or Gmail synchronization.

The six threads are IDs ending in 4, 6, 8, 9, 10, and 12:

| View | Expected IDs |
| --- | --- |
| Initial online Signal | 6, 12 |
| Offline Noise | 4, 8, 10 |
| Offline All | 4, 6, 8, 9, 10, 12 |

Only the initial Signal view and its sidebar unread badge may receive an online
Mail response. The badge gets only unread Signal rows; Noise and All remain
unavailable online. The other rows arrive via metadata backfill. Tests wait for
the real signal and noise completion checkpoints (four pages) and check the
fixture served four distinct pages (a page whose hydration a foreground cache
write superseded is refetched by design, so requests can exceed pages), then read the six
normalized records through native IPC before changing filters. Tab changes
activate the labeled controls (the Inbox view radio for Noise, the All mail
sidebar row for All) with DOM `click()` and verify the selected state before
checking results. This exercises the real UI handlers, but
not pointer hit-testing: WebKitWebDriver's native clicks can land on an adjacent
row in the Tauri window, and All is now beyond the numeric tab shortcuts.
Assertions compare exact row identities, not just counts.

## Native external-link regression

After rebuilding the native binary, run `bun run native:e2e:links` inside the
same `.#tauri-e2e` shell. This focused suite serves a small HTML fixture instead
of the full frontend; it uses the real app's window creation, navigation plugin,
Tauri event IPC, and Linux WebKit. No login, backend, or frontend WASM is used at
runtime. A disposable `xdg-open` executable records launches at the OS process
boundary so no real browser or external network request is started.

Checks include the plain PR anchor inside a propagation-stopping panel, pointer
and keyboard activation, a normal `_blank` link, same-frame external navigation,
`window.open`, and absolute/relative Macro app links. Each external activation
must launch exactly once and retain the original webview. Prevented clicks and
browser-only/local-file popup URLs must not launch anything. The desktop JS click
interceptor must be absent. A trusted standalone HTML document must open in a
separate native window, not be converted to an SPA navigation or external launch.
Artifacts are under `test-results/native/links-*`.
This is Linux coverage; macOS/Windows native popup handling and the unchanged
mobile JS fallback need platform-specific verification.

## Native notification activation regression

After `bun run native:e2e:build`, run `bun run native:e2e:notifications` in the
same `.#tauri-e2e` shell. A disposable Rust notification daemon owns only the
isolated session bus. The production Linux notification adapter runs in the real
WebKit window and calls the actual native commands; no IPC is mocked. The suite
checks the advertised default action, two independent notification handles,
activation-token/click delivery through GTK to the correct JS callback, dismissal
without navigation, and explicit close. Artifacts are in
`test-results/native/notifications-*`.

This is not a compositor focus test: Xvfb has no Wayland activation protocol. On a
real desktop, separately check clicking a notification with Macro minimized,
hidden, or on another workspace. Both the shell and GTK must support activation
tokens for Wayland focus. It also does not test process relaunch or authenticated
notification-target rendering (the callback navigates a local fixture).

## Exhaustive filter-selection matrix

```sh
bun run native:e2e:matrix
```

This exercises the Soup-backed Email, Tasks and Channels views and the current
Files view. It generates requests with their **production query builders**,
including the real Files presets/type refinements and GraphQL translation.
Grouping is pinned to `none` and sorting to `UPDATED_AT DESC`; neither selector
is covered yet.

All registered Email and Tasks tabs must have an explicit source classification.
The nine Soup-backed Email tabs include Favorites and Archived; the three task
predicate tabs are My tasks, All tasks and Created by me. Scheduled email uses
the scheduled-message service, Reminders gets membership from its reminder
collection, Spam and Trash read GraphQL Soup server pages for provider
folders (`provider-folder-server-page`), and
Tasks → My projects, All projects and Created by me use project collections.
Those separate surfaces are reported in `outsidePredicateMatrix`, not exercised through their
dormant Soup queries or claimed as offline predicate coverage. They need separate
source-specific tests. Adding an unclassified tab fails the registry guard.

The Cartesian product includes every static option and every subset of the
bounded fixture domains (two people, two tags and two linked inboxes, including
both All inboxes and an explicit empty inbox selection). Registry assertions
fail when a UI gains an option/facet that has not been added to the matrix.
The corpus has 77 entities and fits within one initial page. Every file type,
including Spreadsheet, has owned and shared examples; snippet and skill subtypes
are keyed by category rather than array position. Mail includes both favorited
and non-favorited threads across linked inboxes and shared-thread scope. The
app chrome may fetch the favorites collection and ID-scoped label previews, but
no preview or filtered-page membership baseline is supplied to native evaluation.
The independent fixture oracle checks Favorites membership and Archived/done
intersections without using the production compiler or cache results.
This suite does not claim coverage of non-Mail offline pagination or every
possible real-world user/tag/file value.

After all nine real backfill lanes finish, the fixture API and WebSockets are
closed. The browser-side runner calls the real Tauri cache host in bounded
read-only batches and asserts exact matching IDs against fixture truth. No
query-specific network baselines are supplied. Mail attachment selections also
run the production client predicates against records selected from the native
cache. Only identical native requests within a batch are shared (attachment
chips intentionally do not change the server AST); every selection is asserted.

Progress and failing inputs are saved to `filter-matrix.json`; the first request
is also saved before native evaluation. Exact per-view count assertions guard
against silently omitted selections: Email 25,920 (9 × 2,880); Tasks 98,304
(3 × 32,768); Files 139,264 (11 type options, including every subset); Channels 3.
The complete matrix has **263,491 selections**. The exhaustive suite has a
90-minute watchdog (individual native
command timeouts are unchanged), rather than the smoke suite's four minutes.
To isolate a failure, use `bun run native:e2e:matrix --matrix-view=tasks`
(or `email`, `files`, `channels`). A focused run is not a full-matrix pass.
The test build keeps the development UI protocol but optimizes the Turso VM and
SQL parser, like production. Unoptimized parser stack frames can exhaust the
native worker stack on valid compound selections; do not reduce matrix coverage
to avoid them.
`filter-corpus.ts` owns fixture facts; `filter-capsules.json` is generated by the
canonical Rust capsule encoder, not a hand-built wire format. After changing
fixture document IDs or server-only facts, regenerate inside Nix:

```sh
bun run native:e2e:generate-fixtures
```

### Shared Files creator regression

```sh
bun run native:e2e:matrix --matrix-view=files-shared-creators
```

This focused 96-selection run reuses the full matrix's Files request builder,
including `applyDocumentTabScope`, the same request-time scope used online.
It checks every fixture creator/tag subset with no type filter, PDF, and PDF +
Code, on Shared and on All as a positive control for owned records. Shared + Me
must be empty; Me + another creator must return only non-owned matches; no
creator selection must return all matching Shared files. No Files query is
prefetched online, and no server membership baseline is supplied to native IPC.

The companion `document-tab-scope.test.ts` tests actual query-store edits,
clearing/restoring creator filters, and REST/flat/grouped GraphQL request parity.
The focused native run does not claim full Files matrix or grouped-offline coverage.

## Offline model and isolation

`run.sh` creates unprivileged user/network/PID/mount namespaces with **only
loopback**, a private D-Bus session and Xvfb display, and a disposable HOME/XDG
profile. The binary has a separate `com.macro.app.e2e` identifier and `macro-e2e`
deep-link scheme, with automatic OTA updates compiled out. No real user cache,
cookies, desktop registration or host network configuration is changed.

Vite and the fixture API have different listeners. Going offline closes the API
listener, in-flight HTTP connections and open WebSockets. The test verifies that
native `platformFetch` can reach it before disconnect and fails afterward, while
native cache reads still work. All external routes are absent for the entire run,
so native HTTP/WebSocket clients cannot bypass browser-only interception.

Vite/WebDriver remain reachable to load lazy frontend chunks and drive controls.
This models **API transport loss** and a webview reload during it, not an
offline packaged-app cold launch.
Linux has no iOS `NWPathMonitor`: the test does not fake `navigator.onLine` or
native reachability notifications. The matrix covers filter evaluation, while
the smoke scenario drives the real Mail tabs. Clicking every dropdown sequence,
packaged-app restart, non-Mail offline pagination, sorting/grouping and iOS
reachability remain separate follow-up scenarios.

## Diagnostics and checks

Every run writes `apps/web/test-results/native/<timestamp>/`:

- `requests.json`: method/path, GraphQL operation/variables, fixture errors (no auth headers).
- `checkpoints.json`: persisted backfill progress.
- `webview.png` / `webview.html`: final UI, plus per-scenario captures on failure.
- `vite*.log` / `tauri*.log`: frontend server, native driver and application output.

```sh
bun run native:e2e:fixtures   # fast schema/pagination/disconnect fixture tests
bun run native:e2e:check      # standalone harness TypeScript check (needs NODE_OPTIONS=--max-old-space-size=16384)
```

- Missing WebKitWebDriver/Xvfb: enter `.#tauri-e2e`, not the default shell.
  This shell also pins the software EGL renderer to the same Nix package set;
  loading a newer host Mesa can otherwise abort WebKit with `EGL_BAD_PARAMETER`.
- `unshare: Operation not permitted`: the host/CI runner must permit unprivileged
  user namespaces. Fail closed; do not remove isolation or run against hosted data.
- Startup timeout: inspect Vite/native logs and request errors first. Never reset
  the developer's cache to troubleshoot; every run already starts clean.
- Exit/interrupt tears down owned processes and removes the temporary profile.
  A four-minute watchdog bounds wedged WebDriver requests and shutdown. Artifacts
  are retained; fixed ports are safe inside the private network namespace.

## Future iOS driver

Keep fixture API data and expected filter cases independent of Linux process
management. `driver.ts` contains WebDriver webview interactions; `runner.ts` and
`run.sh` own Linux launch/isolation. An iOS runner can reuse the fixtures and
assertions with Appium/XCUITest in the app's webview context, but needs its own
simulator installation/profile lifecycle, reachable fixture origin, and native
network-loss control. This change does not install or claim iOS support.

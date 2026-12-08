# Tauri / Mobile Frontend

This crate wraps the shared web client that lives in `src`. There is a
single Vite build that runs identically for web, desktop, iOS, and Android — the
platform is detected at runtime via `getPlatform()` rather than baked into the
bundle.

## Scoped cache hydration

Contact backfill uses the additive `graphql_cache_hydrate_scoped` command with a
required account/storage-generation guard. Register it alongside the deployed
unscoped command; never silently drop the guard for older binaries. JS checks
projection 5 support, and a missing scoped command must reject without fallback.
This requires a native rebuild; legacy unscoped callers remain compatible.

Context-aware person search also needs a rebuild for `graphql_cache_people_context`,
`graphql_cache_people_update`, `graphql_cache_people_search`, and the additive
`graphql_cache_people_resolve_references` and `graphql_cache_people_read_sql` reads. OTA clients detect
missing commands as unavailable, never as an empty directory or a successful write.
These commands keep account/generation admission and ranking inside the shared
engine lock. The leader publisher and Quick Access reader are implemented.
Rebuild native code for person policy version 4 before relying on current before-limit
recipient exclusions and ranked mention/property windows; older policy responses
use bounded server pages. Reference reads return at most two witnesses per label,
never a directory, and cannot bind an unowned cache. A missing reference command
is independently unsupported, not a reason to disable working person search.
SQL support is independent too: execute in the native Turso cache, return bounded
final results, and never replace a missing command with server SQL or enumeration.
Remaining planner/full-list migrations are tracked in the contact design plan.

## Native authentication cookies

The native HTTP plugin stores its cookie jar at `$APPLOCALDATA/.cookies`, which
resolves to `Library/Application Support/<bundle-identifier>/.cookies` on iOS
and macOS. Keep credentials out of `$APPCACHE`: iOS may purge that directory
under storage pressure. The same native jar supplies HTTP and WebSocket cookies;
this is separate from the WebView's browser storage.

Macro passes `$APPLOCALDATA` to the plugin fork's `init_with_cookie_store_dir`;
the plugin owns the `.cookies` filename within that directory. Its default
`init()` still uses the cache directory. Macro deliberately does not migrate
the old cache file, so the first launch after this native update requires
sign-in again. Cookie expiry, refresh, and write behavior are unchanged. This
requires a native app release; an OTA frontend bundle cannot relocate the jar.

The native GraphQL cache's streamed sync opens its stream in Rust with the same
jar: setup installs `sync_stream::CookieSyncOpener` on
`graphql_cache_plugin::CacheState`, which builds a `reqwest` client with the
jar as its cookie provider for each stream. A stream is one long request, so
it gains nothing from a pool, and a fresh client never sends it on a
connection that died while the app slept or was suspended. Without the opener,
`graphql_cache_sync_start` answers `unsupported`. The client asks for gzip and
decodes it (`reqwest`'s `gzip` feature, below). A suspended mobile app
stops the run (`CacheState::stop_sync`); the next run resumes from the last
written page. App exit and the desktop installer go through
`CacheState::shutdown`, which stops the run and waits for the page being
written, so the database still closes cleanly.

## Native HTTP connections

Service requests from the native apps go through the HTTP plugin
(`src/lib/core/util/platformFetch.ts`), not the WebView. The plugin fork keeps
one client for them, so requests to a host share its connections. A client per
request gives every request its own TCP and TLS handshake, which on a slow
mobile network is most of the time the request takes.

Keep the plugin's `gzip` feature on: the services compress a response only for
a client that asks. The feature belongs to `reqwest`, so it also applies to the
app's other native clients (the bundle updater, the desktop updater, uploads).
A decoded response has no `Content-Length`, which is the one thing a web bundle
can see of this.

A connection kept from before a mobile app was suspended can be dead without
either end knowing, and a request sent on it hangs. The mobile resume handler in
`src/lib.rs` therefore calls `Http::reset_connections`; call it from any new
path that learns the network changed. The plugin drops them itself when the
machine slept ten seconds or more since the last request, which covers a
desktop machine waking. Nothing does it for a network change with the machine
awake (the network status plugin reports only online and offline). A
connection that dies silently is then noticed by the plugin's HTTP/2 probe: a
request that hears nothing for five seconds probes, and the connection is
dropped after twenty more without an answer. The wait is that long because the
answer queues behind data in flight, and a shorter one drops connections that
are slow, not dead. An HTTP/1.1 connection, such as one to file storage, has no
probe and waits for TCP to give up. All of this needs a native app release.

A request that sends no `Origin` of its own gets the origin the plugin
recorded when the webview's page started (and finished) loading; the plugin
reads the webview's URL only before it has seen a load. The app builds the
plugin with `unsafe-headers`, so a request's own `Origin` is kept, and an empty
one removes the header. A webview getter waits for the UI thread while
holding the async runtime worker that asked, so one per request stalled every
async command under load; keep webview getters off per-request paths.

Requests on a shared connection share its flow control, so a response body the
page neither reads nor cancels holds data against the others until it is read
or released. The plugin gives a connection a window far larger than a few
abandoned bodies can fill, but not an unlimited one; read or cancel every body
you fetch.

## OTA bundle storage

Both mobile platforms can delete cache files when storage runs low, and they can
take some of a bundle's files while leaving the rest. On iOS the bundle updater
therefore stores downloads and their persistence markers in
`Library/Application Support/<bundle-identifier>/bundle-updates`, not the
purgeable `Library/Caches` directory, excluded from backup because the server
can supply the bundles again. On Android it stores them in the app's data
directory (`/data/data/<package>/bundle-updates`), not its cache directory;
the manifest's backup rules already exclude app data from backups. On both, the
updater deliberately ignores legacy cache contents: the first launch uses
embedded assets and checks for a fresh download. Desktop platforms retain their
existing cache location. A storage change requires a native app release.

Each extraction also writes a completion record beside the bundle directory
(`<n>.complete`) that lists every extracted file and its size, except the
downloaded archive. Before startup serves a saved or completed bundle, and
before a download is reused, the updater checks that every listed file is still
there at that size; otherwise it falls back to the embedded bundle (rejection
`files_missing`) and downloads again. Without this check, a bundle that lost a
startup chunk still has its `index.html`, so the document loads, its scripts
404, and the app shows a blank screen with no telemetry. Records written before
the file list hold only the bundle build and are trusted as before.

## File saving and sharing

The optional `file_export_plugin` registers iOS save/share commands. The web
client stages original bytes in bounded chunks, then UIKit opens the system
save picker or share sheet without an intermediate Macro dialog. Android uses
its existing `android_mobile_plugin` export commands. Older iOS installations
retain Web Share until the next native release; see
[the bridge guide](../file_export_plugin/AGENTS.md).

## iOS Share Extension

`gen/apple/ShareExtension` puts Macro in the iOS share sheet for images,
videos, and one web URL. It writes each item into an `incoming/` folder of the
`group.com.macro.app.prod` App Group, then stamps its modification time and
moves it to `share_<UUID>.<ext>` at the container's top level, so the app only
ever sees finished files. Then it opens `macro://share?files=…`. The app
(`src/share_target`) moves the files into its cache and the web
`ShareTargetProvider` opens the Share to Macro sheet.

- iOS has no supported API for a share extension to open its app. The
  extension calls `UIApplication.open` reached through the responder chain
  (`extensionContext.open` when there is none) and finishes only once iOS
  reports the result: finishing first can tear the process down before the
  open happens. When iOS refuses, or says nothing within 5 seconds while the
  host app stays in front and the files stay put, the extension shows "Saved.
  Open Macro to finish sharing." with a Done button. Items that take over 30
  seconds to load are dropped with "Macro couldn't read this item."
- `get_pending_share_filenames` returns the files the latest link names. When
  none of those is left, it returns the `share_*` files saved in the last 24
  hours instead (a share whose link never arrived) and deletes older ones; the
  two are never mixed into one batch. A link loads exactly the files it names
  and replaces the open share; the share sheet's pickup, on mount and on every
  return to the foreground, asks native code and loads a waiting share only
  when none is open. The sheet mounts only when signed in.
  Loads run one at a time; `pop_shared_files` takes what it returns out of the
  pending set.
- The extension logs counts and outcomes (never content or names) under
  subsystem `com.macro.app.prod.ShareExtension`, category `share`. Filter a
  device's Console on that subsystem to see where a share stopped.
- A simulator build made with `--no-sign` has no App Group entitlement: the
  extension can't save anything and only shows "Macro couldn't read this
  item." Re-sign the app and both extensions with an entitlements file that
  holds just the App Group (`codesign --force --sign - --entitlements …`)
  before testing shares on a simulator.

## App Store rating prompt

The optional `app_review_plugin` asks StoreKit for the App Store rating
prompt. The web client decides when, after a successful action, and older iOS
installations without the command never ask; see
[the bridge guide](../app_review_plugin/AGENTS.md).

## Desktop uploads from disk

The Tauri HTTP plugin's JavaScript sends a request body over IPC as a JSON
array with one number per byte, so the renderer holds about 25 times the body
and the host parses all of it: a 100 MB video crashed the desktop app. Large
desktop uploads therefore never go through it. Rust streams the file from disk
to the presigned URL (`upload_staged_file_to_presigned_url` in
`src/staged_upload.rs`), the way iOS uploads photo-library media:

- **Picked files.** Upload pickers (Drive, and channel and email
  attachments) call `pick_desktop_upload_files` on macOS and Windows
  (`src/desktop/upload_files.rs`, `rfd`): the system picker returns paths, each
  registered under a `desktop-file-` token and allowed in the asset protocol
  scope for previews. JS gets placeholder `File`s for files of 16 MB or more
  and reads smaller ones into real `File`s through the asset protocol
  (`desktopUploadPicker.ts`). Linux keeps the page's file input: rfd's GTK
  backend runs its own GTK thread beside the app's. The editor's media insert
  keeps the file input too, because a placeholder's preview URL holds the
  file's local path and the editor syncs media URLs to collaborators.
- **Dropped files.** The CEF build sets `dragDropEnabled`, so its runtime
  reports dropped paths as `DragDrop` events while Chromium still delivers the
  page's drop. `record_drag_drop` keeps the recent ones, and
  `stage_desktop_upload_file` registers the one matching a dropped `File`'s
  name, size and modification time; when several match, none is registered
  and the file goes through the JS path. The WKWebView macOS and the Windows
  configs keep `dragDropEnabled: false`, because wry's handler would swallow
  the page's drop.
- **Pasted files** of 16 MB or more are cloned into a staging directory and
  hashed (`stage_desktop_pasteboard_files`, `src/desktop/pasteboard.rs`, macOS).

Every upload path calls `stageForNativeUpload` (`nativeStagedUpload.ts`)
before it sends, so a dropped `File` of 16 MB or more uploads from disk however
it reached the uploader. `hash_desktop_upload_file` gives Drive its SHA-256
without reading the file into JS, hashing again when the file's size or
modification time changed since the last hash. The upload reports bytes sent through a
`Channel`, `cancel_staged_upload` stops it, and it fails after two minutes
without progress (ten once the whole file is read and storage has yet to
answer) instead of after a fixed total time.

Older native builds lack these commands; the web client then falls back to the
HTTP plugin, and `createPlatformFetch` refuses a body over 64 MiB
(`NativeRequestTooLargeError`, which asks the user to update or use the
browser) rather than crashing. The same guard covers what no build can hand
to Rust yet: folder uploads (zipped in the page), picks through a file input,
and mobile file inputs. Everything else here ships with a desktop native release.

## macOS app menu and Cmd+W

`src/desktop/app_menu.rs` replaces Tauri's default macOS menu with a copy whose
File menu has **Close Tab** (Cmd+W) instead of Close Window. The menu claims
Cmd+W before the page sees the key, so the item emits `desktop-close-tab` to the
focused window, and `useCloseTabShortcut` (`components/app/tab-layout`) closes
the active desktop tab, or the window when no other tab is open or tabs are off.
Window > Close Window has no shortcut; the title bar's close button is unchanged.
When the key window isn't a Tauri window (a popup wry opened, Web Inspector),
both items close it natively. Until the frontend mounts its listener (a blank
or crashed webview), Cmd+W does nothing; the close button still works.
The frontend's window close needs `core:window:allow-close` in
`capabilities/desktop.json`. Both the WKWebView and Chromium builds use this
menu; Linux and Windows have no app menu and no desktop tabs. The menu is a
native change: it ships with the next desktop release.

Closing a startup window on macOS, by any of these, hides Macro (as Cmd+H
does) instead of closing it, so the app keeps running as macOS apps do
(`hide_instead_of_closing` in `src/desktop/main_window.rs`). Clicking the Dock
icon, switching to Macro or launching it again brings the window back
(`RunEvent::Reopen` and the single-instance callback both call `reveal`).
Quitting (Cmd+Q, the Dock's Quit, an update restart) closes windows without
asking them, so it still quits and still installs a ready update. Other
windows, Windows and Linux close as before.

## Desktop app icons

Only desktop icons carry the ALPHA badge; iOS and Android icons are unbadged.
The macOS icon uses the badged artwork in the Icon Composer source
`icons/macos/Macro.icon`; this artwork is no longer copied from iOS. The macOS-only
Tauri configuration bundles its compiled `Assets.car` and `Macro.icns`, and
declares the icon names in the hand-maintained `icons/macos/Info.plist`, which
the script below does not overwrite. Tahoe uses the icon
composition; older macOS uses the generated fallback. The artwork has no
baked-in rounded tile or transparent border for macOS to place inside another
enclosure.

After changing the macOS artwork or composition, regenerate with Xcode 26.2:

```sh
bash icons/macos/regenerate.sh
```

The Linux and Windows icons composite the badge from that artwork onto the
unbadged tile in `icons/app-icon.png`. Regenerate them after either changes:

```sh
bash icons/regenerate.sh
```

Commit the source and generated files together. They are checked in so desktop
release builds do not need Icon Composer. Verify Finder and Dock rendering at
both 1× and 2× display scale on Tahoe, and on a pre-Tahoe Mac.

## Diagnosing unexpected WebView reloads

Each frontend startup emits `native_webview_started` to PostHog and a
`native.webview.start` OTel span. The event records the loaded HTML bundle build,
native version and launch ID, and navigation type. Native diagnostics retain
WebContent termination counts/timestamps and bundle-update reload dispatch
counts/last source across WebView replacements. Compare counters within the same
native launch: an increased termination count identifies web content process
recovery; an increased updater count identifies an app-requested update reload
attempt.
Dispatch does not prove the JavaScript reload completed. A new native launch ID
means the host process restarted. Missing counters on an older binary mean
unknown, not zero. The properties are also attached to subsequent PostHog events.
Termination reporting is available on iOS and macOS, including Chromium macOS.
Other platforms mark it unavailable and omit termination counts/timestamps even
when the native snapshot includes an unused zero-valued counter.

The Apple termination callback preserves Tauri's default reload behavior and adds
the native evidence before reloading. It does not establish why the web content
process terminated (for example, memory pressure versus a crash); on Chromium
macOS a renderer crash also leaves a [native crash report](#native-crash-reports)
with the same timestamp. Native counters
require a full app release, while the frontend remains compatible with older
binaries.

Each native launch also records how the bundle updater chose its bundle, and
every document in the launch reports it on `native_webview_started`:
`native_bundle_startup_selection` (`saved_ota`, `completed_download`, or
`embedded`; a completed download wins over a saved bundle it is newer than, and
survives the saved bundle's rejection), `native_bundle_startup_saved_selection` (what the saved selection
held: `none`, `unreadable`, `embedded`, or `ota`),
`native_bundle_startup_rejection` (which check a saved OTA bundle failed),
`native_bundle_startup_read_error` (the I/O error kind, such as `NotFound` or
`PermissionDenied`), and `native_bundle_startup_dirs_found` /
`native_bundle_startup_dirs_removed` (numbered bundle directories before and
after startup cleanup), and `native_bundle_startup_check_ms` (time spent
checking a saved OTA bundle, including its file list). A user who was on an OTA
bundle and starts a new launch on the embedded one without a reload dispatch
lost it at startup: `none` with no directories means bundle storage was
emptied, `unreadable` means the files were there but could not be read, and a
rejection names the failed check (`files_missing`: a listed file was gone or
had changed size). On iOS and Android, the first launch of the release that
moved bundles out of the cache directory also reports `none`, because it
ignores the old location. An older
release's embedded bundle predates these fields, but the record lives for the
whole launch, so the document an update reload brings up reports it. Missing
fields mean an older binary or a build with automatic updates disabled.

An update reload normally lands while the page is hidden, which is harmless for
a list and fatal for anything the page is waiting on. A native auth sheet is the
sharp case: leaving the app for a sign-in code hides the page, the reload drops
the JavaScript awaiting the sheet, and the finished sign-in has nowhere to go.
Returning from the sheet foregrounds the app, so a reload that lands while the
session code is still being redeemed, before the login hint is down, loses the
sign-in just the same. The new document never checks identity and shows sign-in
over the session in the native cookie jar.
`holdAutomaticReload` covers this work on the page and sends
`set_bundle_reload_hold` here, because the mobile foreground handler applies a
completed bundle without asking the page. `apply_update` then answers `Held` and
the bundle stays pending until the next hide or foreground after the release.
Each document sends its hold state on mount, so a hold whose owner died cannot
block updates until the next launch. Desktop has no foreground handler to hold
and does not call the command. Mobile requires it. The iOS floor reaches a
binary that has it; the Android floor does not yet. Android binaries without
the command still apply bundles over a pending sign-in, and their embedded
bundle predates the page-side hold, so a fresh install's first sign-in stays
exposed until a newer native release.

`frontend_instance_id` is generated once per document and attached to every
PostHog event (including automatic exceptions/pageviews) and OTel resource.
`native_instance_id` joins both systems to the host launch. A new frontend ID
with the same native ID establishes a document replacement; SPA navigation
keeps both. OTel export still obeys the existing browser telemetry gate.

Frontend reloads go through `reloadApp(reason)`: automatic cache replacement,
accepted update, failed-load recovery, user recovery, or logout. It saves a
one-shot session-storage marker and asks native to record the request before
reloading, waiting at most 250ms for user-requested reloads. Automatic idle
reloads keep their synchronous timing and send native evidence best effort.
An individual diagnostic IPC timeout stops waiting for that event; three
cumulative timeouts disable further writes for the document. Timed-out requests
remain charged against the 32-request budget because the native invocation may
still be pending.
A native command rejection disables writes immediately. Logout cleanup can
bypass the budget, with the same 250ms wait limit.
The next native startup reports
`requested_reload_*`; stale markers older than 30 minutes are discarded. Native
bundle reload dispatches have their own `native_bundle_reload_last_id` and
`native_bundle_reload_last_dispatch_ms`. These are evidence of intent/dispatch,
not proof of the cause of a termination.

New binaries retain 128 diagnostic events and a separate latest frontend
heartbeat in native memory. Events
cover native foreground/background, WebContent termination, iOS memory warnings,
frontend visibility/connectivity, explicit reload requests, and pane
navigations. Keep reload diagnostics at document/native lifecycle boundaries and
pane navigation; UI mount state and streamed text changes do not establish a
reload cause and should not generate native IPC.
The schema accepts no message text, URLs, or content identifiers.

The last split-router middleware records `navigated` when a pane starts
navigating, before its destination loads: the navigation cause, the destination
and previous route ids, and the claimed entity type (`channel`, `md`, `agent`, …)
when the route claims an entity by UUID. Native rejects anything but code-defined
names, and the frontend drops a value it would reject, since a rejected command
disables diagnostics for the document. The entity's id is deliberately absent;
the restored URL on `native_webview_started` usually carries it. Each navigation
in the native app also flushes queued OTel spans, so the work leading up to an
open is exported before a termination while it loads.

From this buffer, `native_webview_started` names the replaced document's last
navigation: `previous_document_last_route`, `previous_document_last_from_route`,
`previous_document_last_entity_type`, `previous_document_last_navigation_cause`,
and `previous_document_last_navigation_at_ms`, plus
`previous_document_last_memory_warning_at_ms` for its last iOS memory warning.
Compare those timestamps with `native_last_termination_ms`. They need the same
recovery lease as replay below. The other `previous_document_*` fields come from
the session-storage [frontend checkpoint](../../docs/native-reload-diagnostics.md),
which also covers older binaries but records counts, not routes.
Heartbeats record visibility and connectivity every five seconds while visible
and at visibility transitions; background throttling is expected. They provide
a last-known responsive timestamp, not proof of a hang or its cause.
Heartbeats cannot evict history. Logout clears history and rejects late callbacks.
Recovery also requires a session-storage lease matching the previous document;
logout deletes it before awaiting native IPC. A missing/blocked lease suppresses
replay, so even a failed native clear cannot export the previous account's history.

After replacement, `native_diagnostic_recovered` PostHog events and
`native.diagnostic.recovered` OTel samples report the buffered evidence.
`source_frontend_instance_id` identifies the old document,
`recovered_by_frontend_instance_id` the uploader, and
`native_event_timestamp_ms` the original observation time. OTel samples use that
original timestamp; PostHog captures recovery now and retains the observation
timestamp as a property. Session storage avoids repeated exports; stable
`native_event_id` values permit deduplication if storage is lost. Export is best
effort, not a server-acknowledged delivery queue. The buffer survives WebContent
replacement but not host termination, and a full ring reports dropped events.

UIKit memory warnings support a memory-pressure hypothesis but are not a WebKit
kill reason. No warning does not rule out memory-related termination. Native
history and memory warnings require a rebuilt app; older binaries report
unavailable coverage and receive no periodic diagnostic commands. These additions
are optional and do not raise the minimum native build for OTA bundles.

The new wire types are generated from Rust (Specta is a dev dependency). After
editing the contract, run from the repository root with the development native
environment configured:

```sh
UPDATE_NATIVE_DIAGNOSTIC_TYPES=1 cargo test --manifest-path apps/web/tauri/Cargo.toml --locked -p app -p macro_bundle_updater_plugin --lib --no-default-features diagnostic_wire_types
```

The same tests without that environment variable check for drift.

## Native crash reports

The desktop app reports its own crashes to PostHog as `$exception`, next to
JavaScript errors, from the next webview start. Nothing goes to another
service, and no crash memory leaves the machine
(`src/crash_reports.rs`, `../../src/observability/native-crashes.ts`).

- **Rust panics** (macOS and Linux): the panic hook writes the message, panic
  location, thread name and backtrace to
  `<app data>/crash-reports/panic-<uuid>.json` before the default hook runs.
  The message is scrubbed first: the user's home directory and login name,
  quoted values, backtick spans other than std's own (`Result::unwrap()`),
  paths, URL paths, IP addresses, email addresses, credentials (`Bearer …`,
  `password: …`, `token=…`, long random tokens) and long numbers are
  replaced. Release builds carry no debug info, so frames have function
  names but no files or lines. A panic on the main
  thread is `fatal`; on another thread the app usually survives, so `error`.
- **Chromium crashes** (macOS): `../desktop-cef/crash_reporter.cfg`, bundled
  as `Contents/Resources/crash_reporter.cfg`, turns on CEF's Crashpad for the
  app's own process and every helper (renderer, GPU, network, utility). It
  names no `ServerURL`, so nothing is uploaded; the CEF fork also refuses the
  `CEF_CRASH_REPORTER_SERVER_URL` override in release builds. Dumps land in
  CEF's root cache path, which is also its Crashpad database:
  `~/Library/Caches/com.macro.app.prod/cef/pending/<uuid>.dmp`. The app reads
  only a signature from each (the `minidump` crate): Chromium's `ptype`, the
  OS exception, and the crashing instruction as module file name, offset and
  Mach-O UUID. The dump is deleted once its signature is sent. Crashes of the
  app's own process still go to the macOS crash reporter as well
  (`BrowserCrashForwardingEnabled`). A main-thread panic aborts the process and
  also leaves a dump; that dump is deleted with the panic report instead of
  being sent as a second crash.
- Linux has no Chromium, so a crash of the WebKitGTK web process or a native
  crash of the app (not a panic) is not reported.

`take_native_crash_reports` offers each report once per process, at most ten
at a time, oldest first. The frontend sends each at once, with the crash's
time as the event timestamp and the report's UUID as the event uuid, and acks
the ones PostHog accepted 15 seconds later; the native app then deletes their
files. A report not yet acked (the app crashed again, or quit) returns at the
next launch, and PostHog drops the resent copy. Delivery is best effort: the
ack doesn't wait for PostHog's answer, so a report sent during a PostHog outage
longer than that may be lost. The Vite dev server and builds without
`VITE_POSTHOG_API_KEY` never start PostHog, so they leave reports on disk. A renderer
crash is reported by the document that replaces it, without a relaunch.

PostHog properties: `native_crash_kind` (`panic` or `native`),
`native_crash_process_type` (`main` for the app's own process),
`native_crash_version` and `native_crash_build_time_ms` of the build that
crashed (from `crash-reports/launches.json`, so a crash before an update is
not blamed on the update), `native_crash_os_version`, `native_crash_arch`,
`native_crash_timestamp_ms`, and for panics `native_crash_thread` and
`native_crash_location`, for dumps `native_crash_exception`,
`native_crash_module` and `native_crash_module_offset`. The event's own
`native_version` is the build that reported it. Dumps are grouped by
`$exception_fingerprint` (process type, exception, module and offset) and
carry `$debug_images`, so PostHog could resolve the frame if symbols for that
build were uploaded; the release keeps no dSYMs and the codec CEF build has
`symbol_level=0`, so for now resolve offsets by hand against the same build.
A crash reported after the user switched accounts goes to the current
person; the signature holds no account data.

To try it, crash a renderer from DevTools with `chrome://crash` in the
desktop-cef dev build (`../desktop-cef/AGENTS.md`), or panic in a command. A
dev build against the Vite server only writes the report (check the files
above). To see it reach PostHog, run a production frontend build made with
`VITE_POSTHOG_API_KEY` set; its next webview start sends the report. The wire types are generated with the
diagnostic types (above).

## Main-thread hangs (iOS)

On iOS the app's main thread also serves every WebView request to the app
(`tauri://` assets and IPC), so while it is blocked the page freezes even with
its JavaScript idle: requests leave late, responses arrive late, and timers
waiting on them fire late. A watchdog thread (`src/diagnostics/hangs/ios.rs`)
pings the main queue once a second. When an answer takes 2 s or more it
suspends the main thread for a moment, copies its return addresses (frame
pointers, bounded to the main thread's stack; no allocation or lock while
suspended), resumes it, and resamples every 4 s while the hang lasts. Symbol
lookup waits until the main thread answers, since it takes the loader's lock,
which a stuck main thread may hold. A hang that ends within the wait that
crosses 2 s is reported without a stack. Time the
whole process spent suspended in the background is not counted: a wait that
overshoots its timeout by a second discards that ping. A hang is timed from
the ping that found it, so `duration_ms` can be up to a second short.

When the main thread answers, the report goes into a 16-entry buffer and the
watchdog emits `native-main-thread-hang`. The frontend
(`../../src/observability/native-hangs.ts`) drains the buffer with
`take_main_thread_hangs` at startup and on each event, and sends
`native_main_thread_hang` to PostHog and a `native.main_thread.hang` sample to
traces, timed at the hang's start: `duration_ms`, `top_frame`, `stack` (the
first sample) and `later_stack` (the last sample, when it differs). A hang that
ends with the app killed is lost.

Frames read `image+0xoffset`, then the nearest exported symbol and the distance
past it when one lies within 64 KiB. Even then the symbol may only be the
nearest export, not the function. Resolve system frames against that iOS
version's symbols (`atos -arch arm64e -o <framework binary from Xcode's iOS
DeviceSupport> -l 0 0x<offset>`). The release strips the app's own symbols
and keeps no dSYM, so `macro+0x…` frames resolve only against a build of the
same commit and toolchain. The wire type is generated like the diagnostic
types (above), by the `main_thread_hang_wire_types` test.

## Linux rendering diagnostics

The app leaves WebKitGTK hardware acceleration and DMABUF negotiation at their
platform defaults. WebKit's default hardware acceleration policy is `ALWAYS`,
subject to system support; an available GPU, compatible driver, display server,
and WebKitGTK build determine the actual rendering path. See the upstream
[hardware policy](https://webkitgtk.org/reference/webkit2gtk/stable/property.Settings.hardware-acceleration-policy.html)
and [graphics architecture](https://docs.webkit.org/Ports/WebKitGTK%20and%20WPE%20WebKit/Graphics.html).

Distinguish software-only test machines from GPU-equipped desktops. Check device
access (`/dev/dri`), the actual EGL renderer in the app's runtime environment,
and driver/display compatibility. A masked JavaScript WebGL renderer string is
not reliable hardware evidence. Do not globally disable compositing or DMABUF as
a performance workaround: that can force more painting onto the CPU. Continuous
status animations must stay inexpensive on software compositing too.

Run native performance investigations, including all WebKit child processes,
in the memory-capped scope from the
[running guide](../../../../docs/development/running-locally.md).

## Running in development

```sh
# Linux and Windows desktop shell (from this directory)
cargo tauri dev

# macOS desktop shell (from ../desktop-cef, using the macro-cef cargo-tauri CLI)
RUSTUP_TOOLCHAIN=1.95.0 cargo-tauri dev

# iOS simulator
cargo tauri ios dev

# Android emulator
cargo tauri android dev
```

The `beforeDevCommand` is `just dev-tauri`, which runs `bun run dev` against the
single `vite.config.ts`.

You can override the dev server host for devices/emulators by exporting
`TAURI_DEV_HOST` before running `cargo tauri …`.

From `apps/web`, use `just ios-dev` (or `PORT=3001 just ios-dev`) to open Xcode
with the native toolchain configured. It prepares WASM with the original shell
environment, then uses the same Xcode compiler/linker setup as `just ios-build`.
This also applies to macOS build scripts and proc macros compiled for the host;
mixing Nix's linker with Xcode's SDK can fail with `library not found for -liconv`.
Tauri starts and manages the Vite server after preparation. Keep `just ios-dev`
running while building in Xcode, and restart it after changing these scripts.

Default native logging keeps Turso at `warn`, including Debug builds: its
per-record/page debug spans are expensive through iOS OS activity logging.
Application and Tao debug logs remain enabled in Debug builds. An explicit
`RUST_LOG` still overrides the defaults; opt into Turso debug logs only for a
focused diagnostic, not startup/performance measurements. Persistent-cache startup
and explicit integrity checks are described in the
[cache guide](../../../../docs/architecture/graphql-cache.md#startup-and-integrity-checks).

The native workspace also optimizes the `turso_core` dependency in Debug builds
and disables only that dependency's internal debug assertions. Its per-cell B-tree
validation otherwise makes large read-only filter queries unrepresentative of
release execution. The app and cache adapters remain debuggable, and their schema,
codec, scope, and queued-write validation is unchanged. Root-workspace storage tests
still exercise the ordinary Debug VM; native integration tests exercise this
optimized dependency profile.

## iOS 27 scene lifecycle

Apps built with the iOS 27 SDK must use the scene lifecycle. Keep the
`UIApplicationSceneManifest` in `Info.ios.plist`,
`gen/apple/app_iOS/Info.plist`, and `gen/apple/project.yml` in sync:

- The fork at `957785f5` uses Tao 0.37, which enables the scene lifecycle from
  the manifest independently of multi-window support. Keep
  `UIApplicationSupportsMultipleScenes` false to retain Macro's single-window
  behavior on both iPhone and iPad.
- Declare `TaoScene` under
  `UISceneConfigurations.UIWindowSceneSessionRoleApplication`.
- Tao registers the delegate dynamically; do not add a separate Swift delegate.
- Mobile foreground handling uses `RunEvent::WindowEvent` containing
  `WindowEvent::Resumed`, not top-level `RunEvent::Resumed` or `Focused(true)`.
  This preserves bundle-update retries on resume without triggering them for
  ordinary focus changes. The event variant and handler are gated to mobile.

The Tao patch in `../Cargo.toml` pins `macro-inc/tao` at `6cbc7628`. It backports
[tao#1257](https://github.com/tauri-apps/tao/pull/1257), including the review's
nullable-accessor fix: cold-start URL contexts and browsing-web activities
are forwarded through the same `Opened` event path as warm links. Nil launch
options are treated as an ordinary launch, not a panic. Macro's existing
frontend-ready buffer handles early delivery; no extra navigation path is needed.

Normal startup and cold/warm custom-scheme links were exercised on iOS 27;
logs showed one event per tested link. Universal-link extraction/filtering is
covered by simulator-executed Tao tests. The share-sheet handoff (Photos to
the Share to Macro sheet, warm and cold) was exercised on an iOS 27.2
simulator, and the extension's open of its app and its fallback card on iOS
26.2. Signed associated-domain delivery, physical devices, and the rest of iOS
26 still need end-to-end testing.
See the fork's [FORK.md](https://github.com/macro-inc/tao/blob/6cbc7628f91db2c5ce588719bf8ba6f2dd6fc1c8/FORK.md)
for provenance and verification. Remove the patch once a compatible Tao release
includes both the cold-start fix and nil handling.

The app and both extensions now require **iOS 15 or later**, matching Xcode
27's minimum supported deployment target. This drops iOS 14 support. The Tauri
configuration, XcodeGen source, and generated debug/release build settings all
use 15.0; no command-line deployment-target override is needed.

The resolved `swift-rs` 1.0.8 supports Xcode 27's SwiftPM; the previous
`--build-system native` workaround is no longer needed. It needs
`llvm-objcopy` from the toolchain's `llvm-tools` component to export the
plugins' `@_cdecl` symbols, which Xcode 27 builds as local; without it, it
only warns and the app library fails to link with undefined `init_plugin_*`
symbols. The Nix dev shell includes the component on macOS; outside Nix, run
`rustup component add llvm-tools`. Tauri CLI 2.11.4 still
mistakes simulators returned by `devicectl` for physical devices. Use
`cargo tauri ios dev --open` and build the simulator destination with Xcode.
Use Xcode's tools rather than Nix's Apple SDK/linker for native builds.

Checked-in configuration tests and the normal/cold/warm/resume simulator smoke
runner are documented in [iOS verification](../../tests/native/ios/README.md).
That guide also records the remaining release checks and a separate legacy
document-rendering finding; passing the smoke test is not full iOS 26/27 parity.

## Building bundles

```sh
# macOS desktop bundle (Chromium; from the repository root)
nix build --option sandbox false .#tauri-desktop-cef-app

# Linux and Windows desktop bundles (system webview; from this directory)
cargo tauri build    # on Windows: the per-user NSIS installer, see below

# iOS / Android release artifacts
cargo tauri ios build
cargo tauri android build
```

The `beforeBuildCommand` is `just build-tauri`, which runs `bun run build` and
emits the frontend into `dist`. Tauri then packages that output
according to `tauri.conf.json`. Tauri embeds every file in `dist`, so
`build-tauri` (and `build-tauri-dev`) delete the source maps first; the OTA
archive leaves them out too. The macOS release DMG builds its frontend in Nix
and still embeds them. PostHog exception frames from native apps are rewritten
to the public web copies (`rewriteNativeFrameUrls` in
`src/lib/analytics/exceptionList.ts`); they resolve while that build's chunks
are still published. Web Inspector on a native build shows minified code and a
failed source map load.

Videos are left out the same way, including from the Nix desktop frontend:
Vite writes them to `dist/web-hosted/`, every native bundle deletes that
directory, and the apps stream them from the web deploy through `webHostedUrl`
(see [videos in native bundles](../../AGENTS.md#videos-stay-out-of-native-bundles)).

From `apps/web`, use `just ios-build` for a release build or
`just ios-build --no-update` to disable automatic bundle updates.
`just ios-build-no-update` remains a compatibility alias. Both modes use
`VITE_POSTHOG_API_KEY` from the environment, fetching it from
Doppler `web-release/prd` if it is unset or empty. Install the Doppler CLI and
authenticate with read access to that config, or supply the variable explicitly.
An unavailable or empty key stops the build before frontend compilation.

Both modes build the frontend with the current shell's toolchain, then select
Xcode's compiler, linker, and tools for the native build and the opened Xcode
session. This avoids Nix's macOS compiler wrapper injecting
`-mmacos-version-min` into an iOS build.
The system `xcode-select` selection is used unless `DEVELOPER_DIR` explicitly
selects an Xcode installation. Keep the recipe running while building in Xcode
so Tauri's options server can supply the build configuration and tool paths.
The native build keeps the selected Rust toolchain and forwards its compiler
to Xcode. Both device and simulator targets are declared in the root
`rust-toolchain.toml`, which also defines Nix's pinned Fenix toolchain. Re-enter
`nix develop` after pulling target changes; Nix's `rustup` shim cannot install
targets into an existing shell. The launcher fails early if the device standard
library is missing. These are local Xcode build recipes; reproducible release
builds also require a pinned Xcode/SDK environment.

The iOS recipes and Xcode's Rust build phase both set `TMPDIR` to macOS's
per-user temporary directory (`getconf DARWIN_USER_TEMP_DIR`). Tauri CLI finds
its options server there before restoring the build environment. Inheriting
Nix's shell-specific `TMPDIR` can leave Xcode connecting to a stale server after
restarting `nix develop`, even while the new CLI process is running. Keep the
build phase in `gen/apple/project.yml` and the generated project in sync.
For direct `cargo tauri ios` invocations from Nix, first run
`export TMPDIR="$(/usr/bin/getconf DARWIN_USER_TEMP_DIR)"` as well.

The Rust library emits `staticlib` for iOS and `cdylib` for Android. Cargo emits
both outputs on iOS, but Xcode links only the static archive into the app.
CallKit's Swift package is part of Xcode's dependency graph, so `build.rs` permits
its initializer to remain unresolved only in the unused iOS dylib. The final
Xcode app link must still resolve `init_plugin_call_kit` from the Swift package.
Do not remove Android's `cdylib` output or disable undefined-symbol checking
globally to work around an iOS link failure.

GraphQL schema SDL is loaded from the frontend bundle through
`graphql_cache_init_with_schema`; the cache engine and Turso remain native.
Set `MIN_NATIVE_BUILD` to the first native release containing this command before
shipping the corresponding OTA bundle. See [runtime schema behavior](../../../../docs/architecture/graphql-cache.md#runtime-graphql-schema)
for compatible additions, queued work, and rollback behavior.

GraphQL hydration checkpoints require the native
`graphql_cache_current_storage_generation` command. When shipping this frontend
through the bundle updater, set `MIN_NATIVE_BUILD_ANDROID` to the first Android
versionCode that implements the command and `MIN_NATIVE_BUILD_IOS` to the first
iOS CFBundleVersion that implements it. Set both together: build numbers are
independent. Production builds (`just build-prod`) read both from
`apps/web/min-native-build.json`; `just ios-bump` raises the iOS one (see
`apps/web/docs/ios-releases.md`) and `just android-bump` the Android one (see
`docs/development/android.md`). The schema 3 manifest carries
`minNativeBuilds: { android, ios }`;
the endpoint returns the requesting platform's minimum in its existing response.
The updater checks that minimum during extraction, restore, and application.
Old schema 2 updaters reject schema 3 and continue using their existing bundle.
Android cannot receive legacy schema 2 updates because their shared minimum
cannot establish Android compatibility. `MIN_NATIVE_BUILD` remains supported
for iOS/desktop-only schema 2 releases.

Desktop reads `minNativeBuild` (`MIN_NATIVE_BUILD`) from schema 3 manifests too.
Its release numbers come from hand-typed tags, so they never gate updater
capabilities: each check sends `manifest_schema`, the newest manifest schema the
updater reads, and the endpoint offers desktop no bundle with a newer schema.
Desktop updaters that predate the parameter reject schema 3 after downloading
it, so they keep their bundle until a native update.

Every new native command used by shared JS must raise the corresponding
platform minimum to a binary that implements it. Optional reachability falls
back to browser connectivity if an older native binary lacks the command.
Deploy the updated native_app_service before publishing schema 3 archives;
an old server returns the legacy minimum and the client rejects the mismatch.
Never lower a minimum to force an incompatible update to apply.

macOS notification delivery requires `send_macos_notification`, which uses
UserNotifications for both authorization and delivery. Ship a full macOS native
release containing this command; a frontend-only update cannot repair the legacy
sender. Before publishing this frontend in a desktop OTA archive, set
`MIN_NATIVE_BUILD` to the first native release containing the command. Older
binaries show an update-required notice instead of falling back to the legacy
notification API, which macOS rejects after UserNotifications has been used.

macOS notification activation additionally requires the retained
UserNotifications response delegate, installed before the event loop starts.
`send_macos_notification` embeds the optional `notificationId` in each unique
request identifier. A click restores/focuses the main window and sends the
destination through the existing buffered deep-link bridge. The frontend queues
it until notification navigation is ready, including on cold launch. Dismissal
does not navigate. Ship this native change with the frontend and raise the macOS
`MIN_NATIVE_BUILD` to that release before publishing an OTA archive; older native
builds ignore the added ID and cannot navigate. Previously delivered alerts have
no destination to recover. Verify the [notification walkthrough](../../../../docs/agent-guide/notifications.md)
in an installed macOS bundle before release.

`send_macos_notification` also takes an optional `subtitle` (the conversation),
`threadId` (stacks a conversation's alerts), and `sender` (`id`, `name`,
`avatarUrl`). A sender makes it a communication notification, as on iOS: the
downloaded avatar replaces the app icon and group conversations show their name.
macOS names a group only when its message has more than one recipient, so a
notification with a subtitle (the channel or document it happened in) carries
two opaque stand-in recipients; without them a signed build titles it with the
sender alone.
The new arguments are optional, so older frontends and native builds keep
working together. macOS honors this only for an app signed with the restricted
`com.apple.developer.usernotifications.communication` entitlement and
`INSendMessageIntent` in `NSUserActivityTypes`; local and ad-hoc builds show the
plain title and subtitle. A Developer ID build carries the entitlement only with
an embedded provisioning profile, so the release workflow requires the
`MACOS_DEVELOPER_ID_PROVISIONING_PROFILE_BASE64` secret next to the certificate.
Create it in the Apple Developer portal: enable **Communication Notifications**
on the `com.macro.app.prod` App ID, create a **Developer ID** macOS provisioning
profile for that App ID and the certificate, and store the base64 profile as the
secret. The DMG build fails if the profile is missing or does not grant the
entitlement to the bundle identifier; renew the secret when the profile expires.

Linux notification activation requires `send_linux_notification` and
`close_linux_notification`. Ship a full native AppImage containing these commands;
a frontend-only update cannot add clickable system notifications. Before publishing
this frontend as a desktop OTA archive, raise `MIN_NATIVE_BUILD` to that release.
Older Linux binaries show an update-required error rather than silently sending
notifications that cannot be activated. The native sender retains the D-Bus
connection, advertises the default Open action, and forwards activation tokens to
GTK before the existing frontend notification callback navigates. Dismissal never
navigates. This supports the running app, not relaunch after the process exits.

Windows notification activation requires `send_windows_notification`, which
shows a toast whose launch URI is the same `macro:///notification?notificationId=`
link macOS uses, with protocol activation. A click, from the banner or from
Action Center after Macro quit, makes Windows open that URI through the
`macro://` handler the installer registers: a closed Macro starts with it and the
buffered deep-link bridge delivers it, and a running one receives it from the
second instance through the single-instance plugin, which reveals the window.
The second instance passes its foreground right on first
(`AllowSetForegroundWindow`), or the window would only flash in the taskbar.
Toasts are shown under the app identifier, the AppUserModelID the installer puts
on the Start menu shortcut; Windows shows nothing for an id no shortcut carries.
`windows/installer-hooks.nsh` also gives that shortcut a toast activator CLSID,
which no COM server registers: without one, Windows drops the toasts from Action
Center once their banner goes.
An older native build without the command keeps the notification plugin's toast,
which shows but opens nothing; no `MIN_NATIVE_BUILD` change is needed.

Extraction writes a sibling `<directory>.complete` record only after checksum,
extraction, manifest, and entrypoint validation succeed. Directories without a
matching completion record cannot be reused or restored. Previously cached OTA
bundles lack this record and fall back to embedded assets on the first native
upgrade; a compatible update can then be downloaded again.

Durable email-draft recovery additionally requires
`graphql_cache_inspect_mutations` and queued `client_metadata` support. Set
`MIN_NATIVE_BUILD` to the first full native build containing both before publishing
this frontend as an OTA bundle. The frontend probes this command before claiming
or enqueueing mutations. An older binary uses the existing uncached fallback and
shows an update-required notice; its existing mutation queue stays intact until
the user installs the native update.

## Windows desktop app

Windows builds this crate on wry, like Linux, so the webview is WebView2
(Chromium); the CEF build is macOS only. `tauri.windows.conf.json` sets what
differs from the shared config:

- `useHttpsScheme`: the app is served from `https://tauri.localhost`, the
  origin `lib.rs` and `tauri_protocol::rewrite_uri` expect on Windows.
  WebView2's default `http://` origin would not match.
- `dragDropEnabled: false`, as in the WKWebView macOS build: wry's native
  drop handler would swallow the page's HTML5 drag and drop. The CEF build
  enables it (see [Desktop uploads from disk](#desktop-uploads-from-disk)).
- An NSIS installer only, installed per user (`%LOCALAPPDATA%\Macro`), so
  neither installing nor updating asks for an administrator. It writes the
  `macro://` handler that sign-in callbacks return through to HKCU, and installs
  WebView2 through its bootstrapper on the rare PC without it.
  `windows/installer-hooks.nsh` stops the bundled `macrod.exe` before the
  installer replaces or removes it, since Windows cannot replace a running
  executable.

Not yet on Windows: desktop tabs and the app menu. The title bar is the native one.

Release builds come from `Build Desktop on Tag` (`xtask_workflows`'
`desktop_windows.rs`). A Linux job builds the frontend in Nix
(`.#tauri-frontend`) and the Tauri release config
(`desktop-release.mjs tauri-config`); the Namespace Windows runner builds macrod
and the installer with MSVC and the pinned `tauri-cli`, installs it silently and
checks the `macro://` handler. WebView2 cannot start there (the runner runs jobs
elevated in session 0), so a GitHub-hosted `windows-2025` job installs it again,
checks the Start menu shortcut carries the app identifier as its AppUserModelID
and the toast activator,
launches it, checks that Macro and WebView2 start and stay up for 30 seconds,
and uninstalls it; only an installer that passed reaches the release. The
bundler downloads NSIS from GitHub on the fresh runner, so the build compiles
once (`cargo tauri build --no-bundle`) and retries `cargo tauri bundle` up to
three times before failing. The unsigned smoke build (`Desktop Windows smoke`,
never published) is the only one that opens WebView2's DevTools port, through
the window's
`additionalBrowserArgs` (Tauri's own switches make WebView2 ignore
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`), so its launch job also checks the page
loaded over the DevTools protocol, and launches Macro the way a notification
click does: cold, with a notification's `macro://` URI as its one argument, and
warm, by opening another through the shell while Macro runs. Each must reach
the page (the app logs `Opening notification` with the id), and the warm one
must leave a single Macro running. The warm URI is read from a real toast in the
notification history when the runner keeps it. A build that may be signed fails if any
config it merges opens the port, and the release launch check fails if WebView2
started with it. A Windows failure leaves
the other platforms' release alone; Windows users stay on their version, and
rerunning the failed Windows jobs adds `windows-x86_64` to that version's feed,
as for every platform below. The update feed does wait for the Windows jobs to end, so keep the
`desktop-windows-signing` environment free of required reviewers and wait
timers.

Signing uses Azure Artifact Signing (formerly Trusted Signing). The bundler
signs `Macro.exe`, `macrod.exe`, the uninstaller and the installer through
`scripts/sign_windows_file.ps1`, which runs SignTool with Microsoft's dlib. CI
holds no signing secret: the job's GitHub OIDC token, for the
`desktop-windows-signing` environment, signs in as an Entra app. Setting it up
takes an Artifact Signing account with a validated organization identity, a
Public Trust certificate profile, and an Entra app with a federated credential
for `repo:macro-inc/macro:environment:desktop-windows-signing` and the
Artifact Signing Certificate Profile Signer role on the profile. Then set the
repository variables `WINDOWS_SIGNING_AZURE_TENANT_ID`,
`WINDOWS_SIGNING_AZURE_CLIENT_ID`, `WINDOWS_SIGNING_ENDPOINT`,
`WINDOWS_SIGNING_ACCOUNT` and `WINDOWS_SIGNING_PROFILE`. While any is empty the
installer is unsigned and stays a workflow artifact (`windows-installer-<tag>`).
A signed build also stays one until `WINDOWS_DESKTOP_RELEASE` is `true`: set it
after a person has tested a signed build on Windows 10 and 11 (sign-in through
the browser and the `macro://` callback, cold and warm; notifications; calls
with camera, microphone and screen share; macrod; an update between two signed
builds). Only then does the installer reach the release as
`Macro-<version>-x86_64-windows-setup.exe` and the update feed as
`windows-x86_64`. Until then a Windows build installed from the workflow
artifact finds no `windows-x86_64` in the feed and reports itself up to date
(`platform_missing`).

`PR CI` builds no desktop installer, as for macOS. To try a branch's Windows
build before a tag, run the smoke build on it by hand
(`gh workflow run desktop_windows.yml --ref <branch>`). Without a Windows
machine, check that the Windows code paths compile with
[cargo-xwin](https://github.com/rust-cross/cargo-xwin) and a rustup toolchain
that has the `x86_64-pc-windows-msvc` target (the Nix shell's has not):

```sh
AWS_LC_SYS_PREBUILT_NASM=1 SQLX_OFFLINE=true \
  cargo xwin clippy --manifest-path apps/web/tauri/Cargo.toml -p app --target x86_64-pc-windows-msvc
```

It needs `clang-cl`, `lld-link` and `llvm-lib` on `PATH` (`nix shell
nixpkgs#clang nixpkgs#lld nixpkgs#llvm`), an `apps/web/dist/index.html`, and
`development` in `.macro-tauri-env`.

The same setup builds an unsigned debug installer, which checks the NSIS
template and `windows/installer-hooks.nsh` (CI's tauri-cli release, plus
`nixpkgs#nsis` for `makensis`), from `apps/web/tauri/src-tauri`:

```sh
cargo-tauri build --debug --runner cargo-xwin --target x86_64-pc-windows-msvc \
  --bundles nsis --config '{"build":{"beforeBuildCommand":""}}'
```

## Desktop window state

The desktop window reopens at its last size, position, maximized, and
fullscreen state (`src/window_state.rs`, backed by `tauri-plugin-window-state`).
The `tauri.conf.json` window size only applies to the first launch. A saved
position that no longer lands on a connected monitor is ignored and the OS
places the window. State is written to `.window-state.json` in the app config
directory on quit; delete that file to reset. Mobile is unaffected.

Launching Macro while it is already running exits the new process in
`tauri-plugin-single-instance` before it creates a window. The running process
then unhides the app and shows, unminimizes and focuses its window, rebuilding
it from the startup config if it no longer exists (`src/desktop/main_window.rs`).

## Desktop web bundle checks

The bundle updater checks for an OTA bundle when it starts, and after an
applied bundle reloads the page. Mobile checks again each time the app returns
to the foreground (the `#[cfg(mobile)]` resume handler in `src/lib.rs`).
Desktop does it from the page (`src/lib/tauri/bundle-update-checks.ts`):
every 30 minutes, and when the window comes to the front or the computer
wakes 10 minutes or more after the last check, timed by the wall clock. It
asks only while no check runs and no downloaded bundle waits, not while
Restart to update prepares, and not at all in a build that never checks by
itself (debug, recording) until someone checks by hand. A production app asks
the production auth service, which offers only the production web deploy
(`macro.com/app/bundle-manifest.json`). A downloaded bundle applies by
itself (`src/lib/tauri/bundle-auto-apply.tsx`) when the person won't notice
and a reload loses nothing. The window must be in the background (hidden or
not focused) or have had no input (pointer, keys, wheel) for 60 seconds. A
window that lost focus within 1.5 seconds of a click or key press in it
probably opened a dialog of its own (a file chooser, a save panel), so that
doesn't count as the background: nothing applies until focus comes back or
the window is hidden. A withdrawn bundle (`ClearRequired`) reverts to the
embedded one under the same rules, without the toast. No
reload hold may be set, focus may not be in a text field with text in it, and
Restart to update may not be preparing. It tries when the download finishes,
when the last hold is released, when focus leaves a field or the window, when
text in a field changes, when the window is hidden, and once input has
stopped for 60 seconds. It first saves registered editors and local query
persistence, as Restart to update does, giving up after 15 seconds; if the
person came back meanwhile it waits for the next quiet moment, and after a
click or key press during the save it saves again before applying. The document the reload opens shows a "Page reloaded to start latest
version of Macro." toast, once the updater acknowledges it loaded the new
bundle (`ack_bundle_update_reload`) and the page that applied it left its
marker in session storage; an update applied at launch shows nothing. The
rail offers no button for it. Every check the page
sees becomes a PostHog `native_bundle_check` event and a `native.bundle.check`
span (`src/observability/native-bundle-check.ts`) with its trigger
(`startup`, `timer`, `wake`, `focus`, or `other` for Settings and Restart
staging), outcome, and whether it downloaded; `partial` marks a startup check
the page saw only after it began. A check the updater refused to start is
reported as `failed` with the trigger the page asked for.

## Desktop native updates

Release builds for macOS (Apple silicon and Intel), Linux AppImage and Windows
check for native updates after startup and every six hours by the wall clock:
the wait reads the clock once a minute, because Tokio's monotonic timers stop
while the computer sleeps, so a check that came due during sleep runs within a
minute of waking. A window coming to the front six hours or more after the
last check starts one too (`desktop_update::on_focus`). The download streams into
`native-update/` under the app's local data directory (Application Support on
macOS, never a purgeable cache): `download.partial` while it arrives,
`download.bin` once complete, and `download.json` naming the version and
signature they belong to. A quit, crash or failed attempt keeps what arrived;
the next attempt or launch, offered the same update, resumes with an HTTP
`Range` request (a server that answers with the whole file replaces the saved
bytes), and a complete file is reused without downloading. A different
offered update, a release that needs a newer OS, or a feed that offers none,
deletes the saved files. The whole
file is verified with Tauri's updater signature (the updater's own
`minisign-verify` check, `desktop_update/desktop/download.rs`) before it becomes
eligible for installation, and read and verified again just before installing;
bytes that fail are deleted, so the next check downloads afresh. A successful
install (on Windows, starting the installer) deletes them too. Without an app data directory native updates stay
disabled. The download uses the updater's timeout and proxy settings. While
the app stays open, the six-hourly check keeps running with an update ready, so
an app left open for days doesn't install the first update it downloaded and
find the next one on relaunch. A newer release downloads into `native-update/next/`
while the ready update stays installable, and replaces it, in one rename, only
once verified; it is then offered as a new update, not as another try at an
install that failed (`failedInstallVersion` is cleared). A failed download, a feed
that offers nothing newer, or a release this Mac can't run leaves the ready
update as it is. The next launch deletes a staged download a quit left
behind. A feed with no build for this platform (Windows while its releases
are unpublished, or a platform whose publish failed) offers nothing: the
updater refuses it before comparing versions, so the check reports
`platform_missing`, shows the app as up to date, keeps a ready or saved
download, and checks again on the six-hour timer instead of retrying.
A ready update installs on normal app quit;
closing/hiding a window only installs if it actually exits the app. No network
work is started during quit. Errors retry with backoff.

The ready notification and Settings → Desktop App offer **Restart to update**. Explicit
restart waits for registered canvas/PDF saves and local query persistence, and is
blocked during calls, uploads and imports. Native installation closes the native
cache and excludes concurrent frontend OTA reloads. On Windows the app stops
macrod, starts the verified NSIS installer in passive mode and quits normally;
the installer reopens Macro only after **Restart to update**
(`desktop_update/desktop/windows_installer.rs`). The updater plugin's own
`install()` is not used there: it exits the process itself, skipping the
app's exit handling, and always reopens the app, which on Windows would follow
closing the last window. Neither update channel wipes
user data.

Before Restart installs, the page checks for the deployed web bundle and waits up to
10 seconds for it to download (`stageDeployedBundle`, `src/lib/tauri/stage-bundle.ts`;
span `native.update.stage_bundle` with its outcome), then restarts whatever the
check found. A new release embeds the bundle from its release commit, which is
usually older than the deployed one, so without this the first launch would
download it and reload a second time to apply it. The download stays
pending (`pending_bundle_root`), and startup keeps it even when it rejects the
saved bundle the old app ran, and prefers it over a saved bundle it is newer than;
it is applied before the first document loads, so the new launch reports
`native_bundle_startup_selection=completed_download`. A check that no longer
offers a pending download (a rolled-back deploy) forgets it, so a later launch
can't start on it. Installs on quit don't stage, since quitting starts no network
work, and neither does a restart that unfinished or unsaved work blocks. Mobile updates remain managed by the app stores. Debug, recording,
branch, and `--no-default-features` builds do not auto-install native updates.

When an install fails, **Restart to update** relaunches the version still
installed; a quit stays quit, because the person asked to quit. On Windows the
app's part ends once the NSIS installer starts, and the installer reopens Macro
itself, so the app only exits; it relaunches only when the installer could not
start. The common
failures (a read-only or translocated bundle, a declined admin prompt, a bad
archive) leave the old app in place, and the AppImage updater restores its
backup. On macOS the pinned updater keeps its backup of the old app in a
temporary directory, so a failure after it moved the old app out can leave no
app to relaunch; the app then just exits. The next launch reads the
install record (see [update telemetry](#update-telemetry)), reports
`install_failed`, and keeps the target version as `failedInstallVersion` in
the status it gives the webview (`get_native_update_status`, generated as
`src/lib/tauri/generated/native-update-status.ts` by
`UPDATE_NATIVE_UPDATE_STATUS_TYPES=1 cargo test --manifest-path apps/web/tauri/Cargo.toml --locked -p app --lib native_update_status_wire_types`).
A failed install keeps the saved download (unless it no longer verified, which
deletes it), so the launch's first check, offered the same update, reuses it
without downloading, or resumes or restarts the download otherwise; meanwhile
the rail's update popover and Settings → Account say the last update couldn't
be installed, and once it is ready the popover offers **Try again**, which
restarts to install it.

`../desktop-release.json` is the public release configuration; its checked-in
defaults disable updates for local builds. `bun apps/web/scripts/desktop-release.mjs prepare <ref>`
(run from the repository root) updates this tracked file in CI
before Nix evaluates either package (and before the Windows frontend job builds
the Windows release config). Every package receives the same native version,
OTA compatibility build number, and source commit timestamp for the embedded
frontend. That timestamp is earlier than the OTA bundle the web deploy builds from
the same commit (numbered by build time), so the embedded bundle manifest also
records the commit (`prepare` writes `gitSha` into `desktop-release.json`, since
the file it rewrites leaves the Nix flake without a rev; Nix passes it as
`GIT_SHA`), and desktop update checks send it as
`current_git_sha` while the embedded bundle is active: the server offers no
update when the deployed bundle comes from that commit. Existing `vYEAR.MONTH.DAY.REVISION` tags map to
`YEAR.MMDD.REVISION` SemVer, e.g. `v2026.10.6.1` → `2026.1006.1`. Three-part stable
SemVer tags also work. Each component must be at most 9999. Do not reuse a version
or rebuild an already published tag; publish a higher version for fixes/reverts.

The combined desktop workflow is the only publisher. It exports the final
relocated/signed macOS app, notarizes and staples it, and archives it as
`.app.tar.gz`, once per Mac architecture. The Intel build
(`Macro-<version>-x86_64-darwin.{dmg,app.tar.gz}`, feed key `darwin-x86_64`)
runs on release tags only once `../desktop-cef/cef-codecs.json` pins its codec
CEF.

Every platform publishes on its own. Each attaches its installer to the
versioned release as soon as it builds (`publish-linux`, `publish-macos`,
`publish-macos-x86_64`, `publish-windows`). `publish-release` waits for all of
them and the Mac QA, then signs and lists in the feed every platform whose
installer reached the release, the Mac apps only once QA passed; it runs when
at least one platform may be listed, so nothing is promoted when nothing built.
A platform whose build failed or was skipped is left out of that release's
feed. Its installed apps then report a failed check (the feed has no entry for
them) and stay on their version until a release includes it; the feed has one
version for every platform, so an older package can't be carried forward. A
failed build raises the native-build alert. Rerunning its failed jobs (never
"Re-run all jobs", which would re-upload installers the feed already signed)
adds the platform to that version's feed: publication merges a same-version feed into the
promoted one, adding platforms and refusing to change any listed one. The Linux AppImage, the macOS archives and, when
it is released, the Windows installer receive updater signatures outside Nix. `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
live in Doppler `macos-release/prd`, read using the existing
`MACOS_RELEASE_DOPPLER_TOKEN` CI secret. Only the corresponding public key is
committed. Keep this private key: changing the embedded key requires a transition
release signed with the old key.

The macOS feed entry carries `minimumSystemVersion`, the minimum from
`../desktop-cef/tauri.conf.json` (the app's `LSMinimumSystemVersion`; see
`../desktop-cef/AGENTS.md`). An installed app on an older macOS treats that
release as no update, since macOS would refuse to open it after installation.
Apps released before that check don't read the field.

Versioned GitHub Release assets are immutable. Publication retries reuse and
verify any already-published signatures, since newly generated signatures include
the signing time. The stable manifest is uploaded last to the dedicated
`desktop-stable` prerelease's `latest.json` asset, after every package and signature
exists. Promotions are serialized and reject older/equal versions; unrelated SDK
or daemon releases cannot move the desktop update feed. A brief missing manifest
during replacement is treated as a retryable check error.

Promotion of the Mac apps waits for the `QA macOS release app` job: it mounts the notarized DMG
the release built, checks it against the build's `macro-dmg-SHA256SUMS` and its
stapled Gatekeeper verdict, and launches the app from it on the macOS runner's
GUI session with the smoke suite of `apps/web/tests/macos/qa.mjs` (window,
screenshot, soak, crash report, clean quit, app log). A launch that shows no
window or screenshot is retried once; a crash, crash report, panic or a second
failed launch fails the job, so the Mac apps are left out of the feed (installed
Mac apps stay on their version) and their download links keep the previous
installers while the other platforms are promoted, and `Alert native build
failures` says so in its post. The versioned release still gets the Mac
installers `publish-macos` attaches, but not their update signatures
`publish-release` makes, so `Desktop Release Watch` reports those missing 4
hours later unless a re-run has promoted the Mac apps.
The release app embeds the production PostHog key, so the job blocks the
analytics proxy host (read from `src/lib/analytics/analytics.ts`) in
`/etc/hosts` before the launch. The job's `macos-qa-release-*` artifact holds
`summary.md`, screenshots and logs. After a flake, re-run the failed jobs:
`qa-macos` reruns, then `publish-release` promotes. `Desktop QA macOS` (workflow
dispatch, any ref) runs the same harness on an unsigned build; its `full` suite
adds the src-tauri `cargo test`, linked with the DMG build's Apple linker
(`.#tauri-desktop-apple-linker`) because Nix's cctools `ld` crashes on it.

Public download links never name a version. While `desktop-stable` serves a
release's `latest.json`, the next step of the same job copies that release's
installers onto `desktop-stable` as `Macro-macos-arm64.dmg`,
`Macro-macos-x86_64.dmg` and `Macro-linux-x86_64.AppImage`, so they always match what auto-update installs. Each
copy is uploaded under a staging name and then renamed over the old one, so the
link is never missing for the length of an upload; an installer whose bytes are
already there is skipped, and reruns of an older tag change nothing. Customers
use `https://macro.com/download/mac`, `/download/mac-intel` and
`/download/linux`, which the website's
edge redirects to those assets (`apps/marketing/seo/download-redirects.json`), so
the hosting can move without changing the links. A new platform (Windows) adds a
fixed name in `publish_desktop_download_links.sh` and a redirect in that
manifest. Each installer is replaced only by a release that lists its platform
in the feed; one without it leaves the previous copy, which installs and then
updates itself. Both download pages offer Intel only while the manifest has
`/download/mac-intel`.

Failed releases post to the Macro Alerts channel. `Alert native build failures`
posts when any job of `Build Desktop on Tag` fails or times out, or when a tag's
run is cancelled without a newer run for the tag replacing it, and names the tag,
the failed jobs and the run. `Desktop Release Watch` runs hourly and posts when
a production release (`vYEAR.MONTH.DAY.REVISION`, not a prerelease) still lacks
its DMG, AppImage or signed update archives 4 hours after it was published, and
names the tag's latest desktop run and how it ended. That catches the runs that
never start, wait for a runner or end without uploading.

Bootstrap requires one manual native upgrade: older binaries cannot acquire the
Rust updater through a frontend OTA. Before promoting the first release, test two
consecutive signed builds on installed macOS, Linux and Windows apps, including offline
launch, read-only install locations, quit, restart, and preservation of local data.
Builds run directly from a mounted DMG or the Nix store are not writable installed
apps. For a broken release, stop promotion and release the last working code under
a higher version. No automatic crash rollback is implemented.

### Update telemetry

Every check and install outcome becomes a PostHog `native_update_outcome`
event and an OTel span, sent by the frontend because the host has no exporter.
The coordinator queues up to 32 reports (`desktop_update/report.rs`) and emits
`native-update-report`. The page drains them with `take_native_update_reports`
when it mounts and after each emit, so each report goes out once. A check
carries `check_trigger` (`launch`, `timer`, `wake`, `focus`, `retry`, or
`bundle_required` when the web bundle updater asked; null for installs) and
reports `up_to_date`, `platform_missing` (the feed has no build for this
platform; not a failure, so a macOS or Linux publish that left its platform out of
the feed shows only as this outcome), `needs_newer_os` (a newer release whose
`minimumSystemVersion` this Mac is below, with that minimum; not downloaded),
`update_found` then `downloaded` (with `resumed_bytes`, the bytes kept from an
earlier launch or attempt; equal to `download_bytes` when a saved download was
reused whole), `check_failed` or `download_failed` (span `native.update.check`,
timed by the host, with a `native.update.download` child; `update_found` is a
PostHog event only). Failures
carry `consecutive_failures`. Installs run as the app quits, so before
installing the app writes `native-update/pending-install.json` under the app's
local data directory, adding the failure if `install()` returns one. The next
launch reads and deletes it. It reports `installed` when it runs the target
or a later version, otherwise `install_failed` with the recorded failure or
`interrupted` (span `native.update.install`). Reports carry `current_version`,
`target_version`/`from_version`, `trigger` (`quit` or `restart`), and on macOS
`bundle_location` (`applications`, `translocated`, `mounted_volume`,
`elsewhere`): a translocated or mounted app can't be replaced. A failure has a
closed `kind` and, where they apply, `io_kind` (a `std::io::ErrorKind` name)
and `http_status`. The schema never copies error text, because updater and IO
errors can name paths in the user's home directory. Delivery is best effort,
like recovered diagnostics: a report is taken from the host before PostHog or
the span exporter sends it, so a reload or quit in between loses it (an install
is still reported by the next launch). To find one user's update
history in PostHog, filter `native_update_outcome` by person and read
`native_update_outcome`, `native_update_failure_kind` and
`native_update_io_kind`. The wire types are generated with the diagnostics
types (`generated/native-update.ts`, same command as above).

The Rust coordinator tests exercise the pinned updater against a local HTTP
server with a test-only public key and signed fixture (the test private key is
discarded), including corrupt signatures, older versions, resumed and reused
saved downloads, servers that ignore `Range`, and saved bytes changed before install. Release metadata tests
run from `apps/web` with `bunx vitest run --project scripts scripts/desktop-release.test.ts scripts/desktop-signing.test.ts`.
Frontend preparation tests are in the web `tauri` Vitest project. Native replacement/notarization still
requires platform release testing; mocked HTTP tests never replace the test runner.

## Unit tests in PR CI

`PR CI` builds the desktop app on Linux and runs the library tests of `app` and
`macro_bundle_updater_plugin` (`Desktop app / Test on Linux`,
`desktop_check.yml`) when a pull request changes `apps/web/tauri/`, a
root-workspace crate it builds (such as `crates/local_cache/cache_core`) or the root
`Cargo.toml`, the generated wire types in
`apps/web/src/observability/generated/`, or the Nix shell. A new path dependency
needs its crate in that workflow's `PATHS` (`desktop_check.rs`); its test fails
otherwise. The job stubs the frontend build as `desktop_qa_macos.yml` does. Locally,
from the repository root:

```sh
mkdir -p apps/web/dist && echo '<!doctype html>' > apps/web/dist/index.html
echo development > apps/web/tauri/src-tauri/.macro-tauri-env
nix develop .#tauri-linux --command cargo test --manifest-path apps/web/tauri/Cargo.toml --locked -p app -p macro_bundle_updater_plugin --lib
```

The Linux notification tests start a private `dbus-daemon` with their own
configuration, so they need no session bus or `/etc/dbus-1`. The macOS-only
code (the `cef` feature, Apple APIs) compiles only in the macOS builds.

## Automated offline tests (Linux)

See [native E2E](../../tests/native/README.md) for the isolated WebDriver setup,
fixture-backed backfill smoke test, and offline Mail filter regression. Use
`nix develop .#tauri-e2e`; this exercises the native cache, not browser WASM.

## Platform aware UI

On iOS, `layout_plugin` publishes UIKit's current horizontal size class and
preferred vertical navigation edge to the shared UI. The mobile dock becomes a
sidebar on iPhone Duo's vertical-bar layouts, follows the outer edge in Split
View, and returns to the bottom in horizontal-bar layouts. The vertical dock
uses UIKit's bar layout region within the system column, below its controls;
content and composers retain their independent safe areas without reserving a
second navigation column. The app supports
iPhone landscape as well as portrait; do not infer layout from orientation or
the main screen. The layout bridge also corrects keyboard frame changes against
the current webview's bottom edge; floating and off-window keyboard frames do not
reserve the full keyboard height. See [the layout bridge](../layout_plugin/AGENTS.md).

Use the helpers in `@core/util/platform` (`isTauri()`, `getPlatform()`,
`isMobilePlatform()`, etc.) anywhere you need to branch behaviour, register
extra routes, or mount native-only UI. Pair those checks with the
`MaybeTauriProvider` from `@macro/tauri` to keep native-specific wiring
localized while rendering everything through the shared `src` entry
point.

## Desktop memory recording (macOS)

The frontend tags traces and logs with `app.runtime=tauri`, `app.platform`,
`service.instance.id` (a new UUID per native launch), `macro.native.pid`, and
`macro.native.version`. The shared `service.name=web-app` remains unchanged.
Browser sessions instead have `app.runtime=browser`.

Quit an existing Macro instance first, then launch the built **app bundle**:

```sh
open -a /absolute/path/to/Macro.app --args --record-memory \
  --otel-traces-url https://macro-prox-prod.macroverse.workers.dev/i/otlp/v1/traces
```

For dev telemetry use `https://macro-prox-dev.macroverse.workers.dev/i/otlp/v1/traces`;
for a local collector use its full HTTP `/v1/traces` URL. The endpoint is required
and applies to this launch only; the corresponding `/v1/logs` endpoint is derived
from it. No collector credentials are embedded in the app. Selecting a telemetry
endpoint does not change which backend the frontend uses.

Recording explicitly enables the frontend OTel SDK regardless of the normal
PostHog/build-time enablement gate and uses an always-on sampler for emitted
frontend spans. This does not override sampling/drop policies in a downstream
collector or backend, or add traces to operations that have no instrumentation.
The title bar shows `Recording <short ID>`; the full `macro.recording.id` and
`service.instance.id` appear in the startup telemetry log. Quit to stop recording.
Launching again creates new IDs. A second launch while Macro is already running
is handled by the existing single-instance plugin and does **not** enable recording
in the running instance. Automatic bundle updates are disabled for a recording
launch so the measured frontend stays on the embedded build.

A native thread samples once per second, retaining at most one hour in memory.
The frontend drains the samples, emits timestamped `app.memory.sample` spans, and
attaches the latest reading to every frontend span at start and at end (the latter
attributes end in `.end`). Readings older than five seconds are tagged `stale` and
are not attached as current memory. Buffer overflow is reported in a telemetry
warning. Reloads reuse the native session; a per-webview sessionStorage cursor
avoids replaying samples already handed to the exporter. Export uses the existing
bounded, best-effort OTel batch transport; this is not a durable local recording,
and abrupt exit, export failures, or buffer overflow can lose telemetry.

Memory fields (bytes):

- `macro.memory.native.{rss_bytes,footprint_bytes}`: Rust host process, which is
  also Chromium's browser process in the CEF build.
- `macro.memory.web_content.{rss_bytes,footprint_bytes}`: frontend processes:
  WebKit WebContent, or Chromium renderers (`<app> Helper (Renderer)`).
- `macro.memory.gpu.*`: the WebKit GPU process or `<app> Helper (GPU)`.
- `macro.memory.network.*`: the WebKit networking process (WKWebView only).
- `macro.memory.utility.*`: Chromium utility processes (network service,
  storage, audio), from `<app> Helper` and its Plugin and Alerts variants
  (CEF only). A role follows the helper bundle a process runs from, so a
  utility process Chromium starts from the Renderer helper (one that needs JIT)
  counts as `web_content`.
- `macro.memory.frontend.footprint_bytes`: sum of measured helper footprints.
- `macro.memory.app.footprint_bytes`: native + frontend footprint sum, present only
  when the native host and a frontend process were measured with no helper-read
  failures.
- `macro.memory.frontend.status`: `available`, `partial`, or `unavailable`.
- `macro.memory.timestamp_ms` / `sample_age_ms`: native sample time and its age.

Launches that are not recording report the process fields above, with
`macro.memory.status=current` and the sample's `macro.memory.error` when it has
one, on the perf-sampled `app.runtime.sample` (once a minute while visible): on
macOS the frontend asks the host for one sample (`sample_desktop_memory`) each
time. They have no `sequence` or `sample_age_ms`. A request that takes over three
seconds reports only `macro.memory.status=timeout`; binaries without the command
leave the fields out.

These are process memory measurements, not JavaScript heap/allocation profiles.
RSS and macOS physical footprint have different accounting; sums are explicitly
process sums and need not equal Activity Monitor's app total.

macOS sampling uses `proc_pid_rusage`. The sampler recognizes WebKit helpers in
WKWebView builds and the CEF helper apps the bundler names after the main
executable (`process_roles.rs`). WebKit helpers are XPC
processes, so PPID alone is insufficient. Attribution resolves the optional
private libSystem SPI
`responsibility_get_pid_responsible_for_pid` at runtime and includes only known
helpers whose responsible PID is this app, or, for a Chromium helper that
disclaims responsibility, whose parent PID is. Without the SPI only the app's
own child processes (CEF helpers) are attributed. If permissions or attribution
are unavailable, frontend coverage is explicitly unavailable. Never
sum every WebKit process on the machine. Launch through `open`/LaunchServices:
executing the binary directly from a terminal may attribute WebKit helpers to
Terminal.
Memory recording is currently macOS-only; normal runtime identification works on
all Tauri platforms. The private attribution API is a compatibility consideration
for future App Store distribution.

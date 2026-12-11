# iOS releases and breaking Tauri changes

The optional `layout_plugin` enables iPhone Duo navigation using UIKit 27.1
traits. It requires a rebuilt native app; older binaries retain the bottom dock
without invoking a missing command. The native/web contract remains compatible.

Native reload history and UIKit memory-warning diagnostics require an App Store
binary update. Their IPC is optional: OTA-only clients retain frontend reload
markers and instance IDs, with missing native coverage explicitly reported.
See [reload diagnostics](../tauri/src-tauri/README.md#diagnosing-unexpected-webview-reloads).

The optional `file_export_plugin` adds the native file save picker and share
sheet. The web bundle probes availability and keeps Web Share on older binaries,
so it does not raise the native floor. The picker itself still needs an App Store
release; see [file exports](../tauri/file_export_plugin/AGENTS.md).

The optional `app_review_plugin` asks StoreKit for the App Store rating
prompt. Older binaries reject its command and the web bundle stops asking, so
it does not raise the native floor; see
[the rating prompt](../tauri/app_review_plugin/AGENTS.md).

(The Android counterpart — `android-update`, `Android Native Check`, Google
Play as the source of truth — is described in `docs/development/android.md`.)

Web bundles ship to installed apps over the air (see
`tauri/macro_bundle_updater_plugin`). On iOS they persist in a backup-excluded
Application Support directory so storage pressure cannot purge them, and startup
serves one only when every file its completion record lists is present; the
updater ignores legacy cache contents (see
`tauri/src-tauri/README.md#ota-bundle-storage`). Native code — anything under
`apps/web/tauri/` — only reaches users through the App Store. A bundle that
depends on new native code must therefore only reach native builds that have
it, and users on older native builds must be pushed to update instead of
receiving that bundle. Apple must approve the matching native build before
its PR merges; Apple then holds it until the prod deploy that ships the
bundle releases it on the App Store.

Generated workflows (plus a gate job in the web app PR checks) and a
checked-in `min-native-build.json` enforce this end to end.

Keep the iOS app named `macro` and retain its unbadged icon assets in
`tauri/src-tauri/gen/apple/Assets.xcassets/AppIcon.appiconset`; the Alpha
icon and app-name branding are Android-only.

## The flow for a PR with breaking native changes

1. **`iOS Native Check`**, a job of the web app PR checks
   (`.github/workflows/web-app-check-main.yml`), runs whenever CI runs on a PR
   against `main` (the `run-ci` label). The required `CI gate` status depends
   on it, so no branch ruleset change is needed. The release starts only
   after CI has run on the head. If the PR touches the iOS native code (see
   "What counts as native code" below) it requires:
   - the iOS release numbers to be bumped relative to `main`, and
   - Apple to have **approved** that exact version + build (held for
     release, or already live).

   Until both hold, the check fails and the PR cannot merge. On same-repo
   PRs, the gate maintains one status comment with the version/build, current
   App Store state, next steps, and a workflow link. Infrastructure failures,
   including an unavailable native-tree hash, are reported as an inability
   to verify the release without instructions to release again, separately from a
   confirmed release requirement. Each gate run refreshes the comment; a
   successful watcher-triggered recheck marks the release verified. Fork PRs
   retain the check logs because their token cannot write PR comments.
2. You bump the numbers locally and commit the result:

   ```bash
   cd apps/web && doppler run --project ios-release --config prd -- just ios-bump
   ```

   This bumps the build number in `tauri/src-tauri/tauri.ios.conf.json`,
   raises the `ios` floor in `min-native-build.json` to it, syncs the
   generated Apple project metadata, and bumps the marketing version
   (`2.0.9` → `2.0.10`) **only if the committed one has already shipped** —
   a version that was never released, or whose submission was withdrawn,
   keeps its string and just gets a new build. The build number is one above
   the larger of the committed number and the highest build App Store
   Connect has ever seen, which is why the command runs through Doppler: a
   release made by hand (Xcode Organizer, `just ios-release`) whose number
   was never committed would otherwise be reused, and the floor derived from
   it would be wrong. Without credentials the bump still runs but warns (and
   bumps the version unconditionally); the release workflow re-checks the
   number against App Store Connect before building and fails with a re-bump
   instruction if it collides.
3. Add the **`ios-update`** label to the PR — once it is ready to merge: the
   **`iOS App Store Release`** workflow
   (`.github/workflows/ios-app-store-release.yml`) first refuses drafts and
   PRs with failing checks (pending ones are waited on, up to 30 minutes; the
   native checks and either platform's release checks don't count, so a failed
   or in-flight Android release never holds this one back), then builds the app from
   the PR head on the Namespace macOS runner with Xcode 27.1 (see
   [Xcode version](#xcode-version)) inside the Nix dev shell (like
   the `ios-preview` label), uploads it to TestFlight, waits for App Store
   Connect processing + export compliance, and submits it for App Review
   (release type: manual, so Apple's approval holds it as "Pending
   Developer Release" until step 5). It comments the outcome
   on the PR. To merge the moment Apple approves, click **Enable
   auto-merge** (squash) on the PR: GitHub then merges it as soon as
   `iOS Native Check` passes. (The workflow doesn't enable auto-merge
   itself: that would need a user token, because a merge set up by the
   Actions token doesn't trigger the push-to-`main` workflows such as the
   dev redeploy.) A failure comment names the step that failed and, for
   the checking steps, quotes the end of its output. To retry after a
   failure, remove and re-add the label.
   The label only works on a PR that is mergeable: GitHub does not run
   `pull_request` workflows on a PR that conflicts with `main`, so the
   release never starts there. The **`Release Label Check`** workflow
   (`.github/workflows/release-label-check.yml`, a `pull_request_target`
   workflow, which GitHub does run) then comments and removes the label;
   resolve the conflicts and re-add it. On a mergeable PR that workflow
   instead comments that the release started, with the version in flight
   and a link to the run.
4. Wait for Apple to approve. The **`iOS Release Watch`** workflow
   (`.github/workflows/ios-release-watch.yml`, every 30 minutes) notices: for
   each open PR labeled `ios-update` it asks App Store Connect whether Apple
   approved the version + build at the PR head and, when it did, re-runs the
   failed jobs of the PR's latest `PR CI` run and comments. It also checks
   the latest standalone web workflow run on that same head, so failed checks
   from before the CI migration get refreshed even when a newer `PR CI` run
   passes. The gate turns green on its own and the PR merges if auto-merge is on.
   (Re-running the job by hand works too. The watcher stops after two
   automatic re-runs per run — counted by its own comments on the PR — so a check
   failing for another reason doesn't retry forever, and GitHub refuses to
   re-run runs older than 30 days: after a review that long, add the `run-ci`
   label to get a fresh run.)
5. The next prod deploy (`.github/workflows/release-production.yml`) ships
   the web bundle, then releases the App Store version:
   - The web build (`just build-prod`) reads both platform floors from
     `min-native-build.json` into `MIN_NATIVE_BUILD_ANDROID` /
     `MIN_NATIVE_BUILD_IOS`, so `dist/bundle-manifest.json` carries
     `minNativeBuilds.ios` = the new build number. Installed apps on older
     native builds stop applying OTA bundles and show the "update from the
     App Store" prompt instead (`NativeUpdateRequired` in
     `src/lib/tauri/TauriProvider.tsx`). The Android floor is independent:
     `just android-bump` raises it; see `docs/development/android.md`.
   - Once the web deploy succeeds, the **`iOS App Store Publish`** workflow
     (`.github/workflows/ios-app-store-publish.yml`) runs
     `ios-app-store.mjs publish`, which releases the version + build
     committed at the deployed commit if it is held for release. A held
     version whose PR is not in the deploy (approved, not merged yet) stays
     held, and an already-live one is left alone. A failed web deploy skips
     the publish, so the native build never goes live ahead of its bundle;
     a failed publish leaves the deploy alone. To retry, re-run the failed
     job in the `Deploy Production Release` run, or release the version in
     App Store Connect. A manual dispatch must run from the deployed release
     tag (**Use workflow from** → the tag) and refuses a branch: `main` may
     already commit another native PR's held version, whose bundle has not
     deployed.

   Because the App Store release starts after the web deploy, older
   installs can see the update prompt shortly before the App Store offers
   the update. They keep running their current bundle meanwhile.

The bump is deliberately a local command rather than something the label
workflow pushes: a `GITHUB_TOKEN` push never re-triggers required checks, so
a CI-pushed bump commit would wedge the PR.

### Non-breaking tauri changes

If the tauri change doesn't break the native/web contract (comments, dev-only
tooling, desktop-only config), add the **`skip-ios-update`** label instead;
the **`Native Check Label`** workflow re-runs just the gate job (and the
status check that depends on it) when that label is added or removed, so the
gate passes without a release and without re-running the whole web suite.
That workflow is not a required check: it waits for the web suite run to
finish first (up to 25 minutes), and the release preconditions ignore it. For a non-breaking change you still want
to ship to the App Store, `just ios-bump --no-min` bumps the versions without
raising the floor.

### Notification launch handoff compatibility

The local `tauri/ios_push_plugin` exposes
`window.__MACRO_IOS_NOTIFICATION_LAUNCH__` at document start. Web bundles use
the durable pending-intent, acknowledgment and native-cover commands only
when that capability exists; older iOS binaries keep their legacy push path.
New watchers pass `launchAware: true`. Older web bundles omit it, so the native
plugin delivers with the legacy contract and does not wait behind a cover for
an acknowledgment those bundles cannot send. This opt-in contract does not
require raising the OTA native floor; the improved cold-launch handoff still
requires shipping the new native binary.

The native cover exists only while a tap is pending. Earlier binaries also
covered the app whenever it left the foreground, which blanked it in the app
switcher and under system overlays; they keep doing so until updated. The web
contract is the same for both, so the change needs no floor raise.

Run `swift test --package-path tauri/ios_push_plugin/store` from `apps/web`
for persisted intent/acknowledgment regressions. A simulator build checks the
UIKit bridge; device verification must include notification launches after
termination/WebContent eviction and ordinary icon resume, as well as auth
failures, account switching, and rapid successive taps. Confirm the app stays
visible in the app switcher and under Control Center and Notification Center.

### Task dependency recipe compatibility

The optional cache `taskDependencyRecipe` argument adds reciprocal optimistic
replay without changing the mutation request. Older native hosts ignore the
argument and use the server's task-state response for settlement-time repair;
reciprocal links and Blocked state update after confirmation instead of optimistically.
Keep the durable source envelope at version 3: its decoder ignores additive fields,
so rollback can still read queued commands. This change does not raise the native
floor or require a native release; use `skip-ios-update` for the compatible change.

### Email Trash restore snapshot compatibility

The optional `emailTrashRestore` field on the cache enqueue result is additive.
Older native hosts omit it, so newer web bundles keep the existing pre-Trash
read and server-confirmation fallback. Older web bundles ignore the extra field
from newer native hosts. The mutation request and durable queue format are
unchanged. This does not raise the native floor or require an App Store release;
use `skip-ios-update` for this compatible change.

### CRM cache command compatibility

New bundles use `current_authority` and `transition_authority` to observe and
retire the cache's session generation. Response writes carry the generation
captured before their request; a supplied stale generation is rejected under the
shared owner lock. Reads and watches do not require a proof or admission claim.
Older bundles omit the optional `generation` argument; the new native plugin
preserves the deployed cache contract for those calls, including writes.
The native plugin regression exercises the old bundle's argument shape. This
preserves the older production bundle's command contract on a newer binary during
rollback, with one known limitation: queue inspection removes copied optimistic
data from legacy queued `SaveEmailDraft` entries for every caller. Authored
command variables remain, but an older bundle may lose its optimistic draft
display or recovery data. The minimum native build only protects the reverse
combination. Older bundles do not acquire CRM cache retirement by upgrading native
code alone. The account-change-style denial clear keeps this command contract:
new web bundles work with installed binaries, which retain selective retirement
until a store release includes the shared engine change. Web workers receive the
full clear with the bundle. See [CRM email privacy](../../../docs/CRM_EMAIL_PRIVACY.md#member-access).

### CRM visibility revision compatibility

The optional `visibilityRevision` field on `CacheAuthority` and the opt-in
`includeVisibilityRevision` argument on `graphql_cache_current_authority` and
`graphql_cache_transition_authority` preserve OTA compatibility in both
directions:

- Older web bundles validate `CacheAuthority` with a strict 5-field schema and
  omit `includeVisibilityRevision`, so newer native hosts strip
  `visibilityRevision` from those replies and from cross-window
  `graphql-cache://authority-changed` broadcasts.
- Newer web bundles pass `includeVisibilityRevision: true` and accept a missing
  `visibilityRevision`: older installed binaries ignore the extra Tauri command
  argument and keep downloaded rows until their next full clear or store
  upgrade. Binaries that still clear on a higher revision in the same team
  reload their cache-backed views once per change until they update; current hosts and
  browser WASM workers record it and keep their rows, which Soup deletions
  prune.

This does not raise `min-native-build.json` or require an App Store or Google
Play release; use `skip-ios-update` and `skip-android-update` for this
compatible change.

### People ranking policy 9 compatibility

People policy 9 adds optional `affinityProfile`, `matchLocalPart` and
`excludeAutomated` fields to the cache's people search, and optional
`macroFrecencyMs` and `emailFrecencyMs` facts to its context updates. Installed
iOS, Android and desktop apps compile policy 5 to 8, whose request structs
deny unknown fields, so one of these fields would fail the whole call. The web
bundle sends them only to a host that has answered a search with policy 9 or
later (`searchWithHostPolicy` in `src/lib/queries/contacts/directory.ts`; the
context publisher probes first, `host-policy.ts`), so older hosts keep their
current ranking until a store release ships the new cache. A newer host reads an older
bundle's requests unchanged; that bundle reads people from the server instead,
as after every policy bump. `readByNativeHost`
(`src/lib/graphql-cache/people/test-support.ts`) freezes the policy 5 to 8
request contracts, and the directory and context publisher tests fail if an
older host is sent a request it cannot read. The cache wasm version is not
bumped. This does not raise the native floor or require an App Store release;
use `skip-ios-update` for this compatible change.

## What counts as native code

Two things:

- **`apps/web/tauri`**, minus what never reaches the iOS binary: anything
  Android-only by Tauri's naming convention (a path component `android`,
  `android_*`, `android.*` or `*.android.*` — the `android_*` plugins, every
  `android/` directory, `android.rs`, `tauri.android.conf.json` and so on),
  `desktop-release.json`, `.helix/`, and Markdown docs. Desktop, macOS,
  Linux, and Windows-only paths are excluded too.
- **A bump of the client cache wasm package version** in
  `crates/local_cache/cache_wasm/Cargo.toml`. The app compiles the cache crates
  (`crates/local_cache/cache_core`, `cache-turso` and what they pull in)
  natively through the GraphQL cache plugin, so a cache change ships to
  iOS only through the App Store. Rather than treating every edit under
  the cache crates as native, the gate uses the version the team already
  bumps when a cache change must ship: a PR that moves it (compared with
  the base branch on the merge ref) is a native PR, and the version is part
  of the provenance hash, so a build only satisfies the gate for the
  version it was built with. The Android gate and release apply the same rule through
  `scripts/android-native.mjs`.

The hash recipe is defined once, in `scripts/ios_native_tree.sh` next to the
workflow sources, mirrored in `ios-app-store.mjs`; the gate's change
detection uses the same exclusions and the same version comparison.

## Several native PRs at once

Version + build number alone don't identify a PR's native code: two PRs
bumped from the same `main` get the same numbers. So the release stamps each
uploaded build with a hash of the native code it was built from (in the
build's TestFlight "What to Test" text), and the checks use it. "Native
code" is defined above. The checks:

- **Collision check** (release workflow, before building): the
  marketing version must be above the latest App Store release, and a
  build at or above the PR's number with a different stamp — another PR, or
  a hand release — fails with "re-bump". The PR's own earlier upload (same
  version, same stamp) is a retry: the release skips the build and goes
  straight to submit.
- **Up-to-date check** (release workflow, before building and again before
  submitting): the head's native tree must equal that of the PR's merge
  result. A head that lacks native code `main` gained since it branched
  would go through App Review but could never pass the gate; the release
  refuses instead, lists the native files `main` changed, and the fix is to
  merge `main`, bump, and re-add the label. When GitHub has no merge result
  (the PR conflicts with `main`, or GitHub hasn't computed it yet) the check
  compares `main`'s native tree with the PR's branch point instead: if
  `main`'s native code hasn't moved, merging can only carry the PR's own,
  whatever files the conflicts are in, and the release goes ahead.
- **Approval check** (the gate): the approved build's stamp must equal the native
  tree of the PR's **current merge result** (fetched through the API, so a
  re-run of the job evaluates today's `main`, not the one the run started
  with).
  Native commits pushed after the release, native code that landed on main
  since (merge main into the PR), or another PR's build that shares the
  numbers, all fail with "bump and re-release": the floor the merge would
  set must describe a build that really contains main's native code.
  Web-only (and Android-only) commits don't change the hash and stay green.
  The flip side: any merge to `main` that touches the iOS native code while
  a release is in review (even a `skip-ios-update` one) changes the merge
  result's hash, so that release has to be bumped and redone after merging
  `main`.
- **One version in flight**: App Store Connect allows one iOS version in
  flight at a time, from review until release, so the second PR's `submit`
  fails naming the version that blocks it. An approved version stays in
  flight until the next prod deploy releases it. Once that one ships (or is
  removed in App Store Connect), remove and re-add `ios-update`; the
  uploaded build is reused. A rejected or abandoned submission blocks
  everyone until someone removes it from review.

In practice: native PRs ship through Apple one at a time, each with its own
number, and the first to release wins its number; the others are told to
re-bump at the earliest check that can know. The next native PR can submit
only after the prod deploy that releases the previous one.

## Pushing to a PR after the label

The label means "release this and merge it when Apple approves", so the
release only starts on a PR that is ready to merge. Pushes afterwards:

- **Web-only commits** need nothing. The native tree is unchanged, the gate
  stays green, and the reviewed build's embedded web bundle is replaced over
  the air after the merge like every other OTA update.
- **Native commits** make the uploaded build stale, and a stale build Apple
  approves would block the PR's next submission. The
  **`iOS Release Drift`** workflow (`.github/workflows/ios-release-drift.yml`)
  runs on every push to a labeled PR and, when `apps/web/tauri` changed,
  cancels any release run still building, withdraws the PR's submission from
  review (the API equivalent of "Remove from Review"), removes the
  `ios-update` label, and comments. GitHub does not run `pull_request`
  workflows on a PR that conflicts with `main`, so a native push to such a
  PR is caught by the watcher instead, within half an hour: it compares the
  in-flight build's stamp with the head's native code and does the same
  withdrawal. The release itself also refuses to
  submit if the native tree moved while it was building, on the PR or on
  `main`. To continue: bump
  (the marketing version stays, the build number moves), commit, push, and
  re-add the label; `submit` takes the withdrawn version record over, so no
  App Store Connect visit is needed. If Apple had already approved the stale
  build, nothing can be withdrawn. It is held for release, so it never goes
  live on its own (the prod deploy only releases the version + build
  committed on `main`), but it blocks the next submission: the comment asks
  you to remove it in App Store Connect (Developer Reject) before re-adding
  the label. A version created before releases were held may still release
  on approval; the comment then says it is going live, and the follow-up
  release should ship as soon as possible.

## Credentials note

The gate and the watcher run `ios-app-store.mjs` from the PR's own merge
result with the same App Manager key the release uses, on every same-repo
PR with native changes (fork PRs get no secrets and fail the gate closed).
A collaborator branch could therefore drive App Store Connect with that
key. If that matters, give the gate a second, Developer-role key in Doppler
(reads suffice for `status`); the watcher's `withdraw` and the prod
deploy's `publish` need App Manager.

## Manual / TestFlight-only releases

`just ios-release` still does a full local build + TestFlight upload without
any Xcode UI (it bumps only the build number). **Commit the bumped number**,
whichever way you release — the automated flow treats the committed build
number as the newest native code, and `just ios-bump` only catches an
uncommitted one when it can ask App Store Connect. It uses the
same toolchain split as `just ios-build` (`scripts/ios-native-env.sh`), so run
it from the Nix dev shell like any other iOS build. See the header of
`scripts/ios-release.sh` for the credentials it needs (`doppler run --project
ios-release --config prd -- just ios-release` covers them), and
`scripts/ios-app-store.mjs` for the underlying App Store Connect commands
(`wait-build`, `submit`, `status`, `publish`). `submit` holds the approved
version for release; `publish` releases only the committed version + build,
so a held version whose build number was moved by a hand release must be
released from App Store Connect.

To check the signed release build without uploading it, run the `iOS App Store
Release` workflow by hand (`workflow_dispatch`) from any branch: its
`build-only` job runs `just ios-release --no-bump --no-upload` and keeps the
IPA as a workflow artifact.

`just ios-build` and `just ios-release` export frontend traces and logs to the
production OTLP proxy
(`ios_production_telemetry` in `scripts/ios-native-env.sh`); set
`VITE_OTEL_EXPORTER_URL` and `VITE_OTEL_ENV` to send them elsewhere.

## Xcode version

Every iOS build compiles with Xcode 27.1 and the iOS 27.1 SDK: the layout
plugin calls iOS 27.1 UIKit APIs, which older SDKs reject at compile time.
Build releases by hand with Xcode 27.1 too (select it with `xcode-select` or
`DEVELOPER_DIR`; `scripts/ios-native-env.sh` honors either).

CI pins it in `IOS_XCODE_VERSION` (`xtask_workflows/src/workflows/steps.rs`).
The `ios-update` release and the `ios-preview` build run on Namespace's macOS
Tahoe slim image (`Runner::MacOsTahoeArm`), which installs several Xcodes
side by side; their first step, **Select Xcode 27.1**, selects that version
with `xcode-select`, sets `DEVELOPER_DIR` to it for later steps, and fails
with the installed list if the image lacks it. Inside `nix develop`,
`DEVELOPER_DIR` points at Nix's macOS SDK, so the iOS toolchain split reads
the `xcode-select` choice instead. To move to a newer Xcode,
check Namespace's image feed for an image that ships it, then change the
constant (and the runner, if needed) and run `cargo x workflows`.

## One-time repository setup

- **Labels**: create `ios-update` and `skip-ios-update`.
- **Branch protection**: nothing to do — the gate is a job of the web app PR
  checks, and the already-required `CI gate` status fails when it fails.
- **Doppler project `ios-release`, config `prd`** (same shape as
  `macos-release/prd`, which the desktop notarization uses; that key has only
  the Developer role, which cannot submit for review, hence a separate key):
  - `APPLE_API_KEY_ID`, `APPLE_API_ISSUER`, `APPLE_API_PRIVATE_KEY` — an App
    Store Connect team API key with the **App Manager** role (Users and
    Access → Integrations → Team Keys) and the contents of its
    `AuthKey_<ID>.p8`
  - optional `APPLE_DISTRIBUTION_CERTIFICATE_BASE64` /
    `APPLE_DISTRIBUTION_CERTIFICATE_PASSWORD` — a base64-encoded Apple
    Distribution `.p12`; without it the release workflow relies on Xcode
    cloud signing through the API key. With it, the runner imports the
    identity and `prepare-signing` downloads (or creates) an App Store
    provisioning profile for every target, including both extensions,
    using that exact certificate. Export uses manual signing so Xcode does
    not request a cloud certificate. The key needs access to Certificates,
    Identifiers & Profiles. Profiles are reused until expired or invalid;
    replacing the certificate creates matching profiles on the next run.
    Temporary project/export settings are restored after the build, including
    failures. For local manual signing, import the `.p12` into Keychain first
    and set `APPLE_DISTRIBUTION_CERTIFICATE_PATH` and its password.
- **GitHub secrets**:
  - `IOS_RELEASE_DOPPLER_TOKEN` — a Doppler service token with read access to
    `ios-release/prd`, used by the iOS workflows
  - `POSTHOG_API_KEY` (already present) — embedded as `VITE_POSTHOG_API_KEY`
    in the release build

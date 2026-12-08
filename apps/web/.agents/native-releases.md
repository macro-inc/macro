# iOS releases and breaking Tauri changes

How native (App Store) releases and over-the-air (OTA) web bundles stay
compatible, and the PR flow for native changes. Gotchas for native code:
[native](native.md). Android counterpart (`android-update`, `Android Native
Check`, Google Play as the source of truth):
[Android development](../../../docs/development/android.md).

## Model

- Web bundles ship to installed apps OTA (`tauri/macro_bundle_updater_plugin`).
  On iOS they persist in a backup-excluded Application Support directory, so
  storage pressure cannot purge them; startup serves one only when every file
  its completion record lists is present; the updater ignores legacy cache
  contents ([OTA bundle storage](../tauri/src-tauri/README.md#ota-bundle-storage)).
- Native code ([what counts](#what-counts-as-native-code)) reaches users only
  through the App Store. A bundle that depends on new native code must reach
  only native builds that have it; users on older builds are pushed to update
  instead of receiving that bundle.
- Apple must approve the matching native build before its PR merges; Apple then
  holds it until the prod deploy that ships the bundle releases it.
- Generated workflows, a gate job in the web app PR checks, and the checked-in
  `min-native-build.json` enforce this end to end.
- Keep the iOS app named `macro` and keep its unbadged icon assets in
  `tauri/src-tauri/gen/apple/Assets.xcassets/AppIcon.appiconset`; the Alpha icon
  and app-name branding are Android-only.

## Optional native plugins that do not raise the floor

Each needs a rebuilt native app for the feature itself; older binaries keep
working and the native/web contract stays compatible.

- `layout_plugin`: iPhone Duo navigation with UIKit 27.1 traits. Older binaries
  keep the bottom dock without invoking a missing command.
- Native reload history and UIKit memory-warning diagnostics: their IPC is
  optional; OTA-only clients keep frontend reload markers and instance IDs and
  report missing native coverage explicitly
  ([reload diagnostics](../tauri/src-tauri/README.md#diagnosing-unexpected-webview-reloads)).
- `file_export_plugin`: native file save picker and share sheet. The bundle
  probes availability and keeps Web Share on older binaries
  ([file exports](../tauri/file_export_plugin/AGENTS.md)).
- `app_review_plugin`: StoreKit App Store rating prompt. Older binaries reject
  its command and the bundle stops asking
  ([the rating prompt](../tauri/app_review_plugin/AGENTS.md)).

## The flow for a PR with breaking native changes

1. **Gate.** `iOS Native Check`, a job of the web app PR checks
   (`.github/workflows/web-app-check-main.yml`), runs whenever CI runs on a PR
   against `main` (`run-ci` label). The required `CI gate` status depends on
   it (no branch ruleset change needed). The release starts only after CI has
   run on the head. If the PR touches iOS native code it requires:
   - the iOS release numbers bumped relative to `main`, and
   - Apple to have **approved** that exact version + build (held for release,
     or already live).

   Until both hold the check fails and the PR cannot merge.
   - Same-repo PRs: the gate keeps one status comment with version/build,
     current App Store state, next steps, and a workflow link; each gate run
     refreshes it, and a successful watcher-triggered recheck marks the release
     verified.
   - Infrastructure failures (including an unavailable native-tree hash) are
     reported as an inability to verify, without instructions to release
     again, separately from a confirmed release requirement.
   - Fork PRs: the check logs carry the status (their token cannot write
     comments).
2. **Bump locally and commit:**

   ```bash
   cd apps/web && doppler run --project ios-release --config prd -- just ios-bump
   ```

   - Bumps the build number in `tauri/src-tauri/tauri.ios.conf.json`, raises
     the `ios` floor in `min-native-build.json` to it, and syncs the generated
     Apple project metadata.
   - Bumps the marketing version (`2.0.9` → `2.0.10`) **only if the committed
     one has already shipped**; a never-released or withdrawn version keeps its
     string and gets a new build.
   - Build number = one above the larger of the committed number and the
     highest build App Store Connect has seen. Doppler supplies the credentials
     for that lookup: a hand release (Xcode Organizer, `just ios-release`)
     whose number was never committed would otherwise be reused and the floor
     derived from it would be wrong.
   - Without credentials it still runs but warns and bumps the version
     unconditionally; the release workflow re-checks the number against App
     Store Connect before building and fails with a re-bump instruction on a
     collision.
   - The bump is local on purpose: a `GITHUB_TOKEN` push never re-triggers
     required checks, so a CI-pushed bump commit would wedge the PR.
3. **Add the `ios-update` label once the PR is ready to merge.** The
   `iOS App Store Release` workflow (`.github/workflows/ios-app-store-release.yml`):
   - refuses drafts and PRs with failing checks; waits up to 30 minutes on
     pending ones. Native checks and either platform's release checks don't
     count, so a failed or in-flight Android release never holds this one back;
   - builds from the PR head on the Namespace macOS runner with Xcode 27.1
     ([Xcode version](#xcode-version)) inside the Nix dev shell (like the
     `ios-preview` label);
   - uploads to TestFlight, waits for App Store Connect processing + export
     compliance, and submits for App Review with release type manual, so
     approval holds it as "Pending Developer Release" until step 5;
   - comments the outcome. A failure comment names the failed step and, for
     checking steps, quotes the end of its output. Retry: remove and re-add the
     label.

   To merge the moment Apple approves, click **Enable auto-merge** (squash):
   GitHub merges once `iOS Native Check` passes. The workflow can't enable it
   itself: that needs a user token, because a merge set up by the Actions
   token doesn't trigger push-to-`main` workflows such as the dev redeploy.

   The label works only on a mergeable PR: GitHub does not run `pull_request`
   workflows on a PR that conflicts with `main`. `Release Label Check`
   (`.github/workflows/release-label-check.yml`, `pull_request_target`, which
   GitHub does run) then comments and removes the label; resolve conflicts and
   re-add it. On a mergeable PR it comments that the release started, with the
   version in flight and a run link.
4. **Wait for approval.** `iOS Release Watch`
   (`.github/workflows/ios-release-watch.yml`, every 30 minutes), for each open
   PR labeled `ios-update`:
   - asks App Store Connect whether Apple approved the version + build at the
     PR head; if so, re-runs the failed jobs of the PR's latest `PR CI` run and
     comments;
   - also checks the latest standalone web workflow run on the same head, so
     failed checks from before the CI migration refresh even when a newer
     `PR CI` run passes.

   The gate turns green on its own; the PR merges if auto-merge is on.
   Re-running the job by hand works too. The watcher stops after two automatic
   re-runs per run (counted by its own PR comments). GitHub refuses to re-run
   runs older than 30 days: after a review that long, add `run-ci` for a fresh
   run.
5. **Prod deploy** (`.github/workflows/release-production.yml`) ships the
   bundle, then releases the App Store version:
   - `just build-prod` reads both floors from `min-native-build.json` into
     `MIN_NATIVE_BUILD_ANDROID` / `MIN_NATIVE_BUILD_IOS`, so
     `dist/bundle-manifest.json` carries `minNativeBuilds.ios` = the new build.
     Older native builds stop applying OTA bundles and show the "update from
     the App Store" prompt (`NativeUpdateRequired` in
     `src/lib/tauri/TauriProvider.tsx`). The Android floor is independent
     (`just android-bump`; see the Android doc).
   - After the web deploy succeeds, `iOS App Store Publish`
     (`.github/workflows/ios-app-store-publish.yml`) runs
     `ios-app-store.mjs publish`, releasing the version + build committed at
     the deployed commit if it is held. A held version whose PR is not in the
     deploy (approved, not merged) stays held; an already-live one is left
     alone.
   - A failed web deploy skips the publish, so the native build never goes
     live ahead of its bundle; a failed publish leaves the deploy alone. Retry:
     re-run the failed job in the `Deploy Production Release` run, or release
     the version in App Store Connect.
   - A manual dispatch must run from the deployed release tag (**Use workflow
     from** → the tag) and refuses a branch: `main` may already commit another
     native PR's held version whose bundle has not deployed.
   - The App Store release starts after the web deploy, so older installs can
     see the update prompt shortly before the App Store offers the update; they
     keep running their current bundle meanwhile.

### Non-breaking tauri changes

- For a change that doesn't break the native/web contract (comments, dev-only
  tooling, desktop-only config), add **`skip-ios-update`** instead.
- The `Native Check Label` workflow re-runs just the gate job (and the status
  check depending on it) when that label is added or removed, so the gate
  passes without a release or a full web suite re-run. It is not a required
  check: it waits for the web suite run to finish (up to 25 minutes), and the
  release preconditions ignore it.
- To ship a non-breaking change to the App Store anyway: `just ios-bump --no-min`
  bumps the versions without raising the floor.

### Notification launch handoff compatibility

- `tauri/ios_push_plugin` exposes `window.__MACRO_IOS_NOTIFICATION_LAUNCH__` at
  document start. Bundles use the durable pending-intent, acknowledgment, and
  native-cover commands only when it exists; older binaries keep the legacy
  push path.
- New watchers pass `launchAware: true`. Older bundles omit it, so the plugin
  delivers with the legacy contract and doesn't wait behind a cover for an
  acknowledgment they cannot send.
- No floor raise; the improved cold-launch handoff still needs the new binary.
- The native cover exists only while a tap is pending. Earlier binaries also
  covered the app whenever it left the foreground (blank in the app switcher and
  under system overlays) until updated; same web contract, no floor raise.
- Test from `apps/web`: `swift test --package-path tauri/ios_push_plugin/store`
  (persisted intent/acknowledgment). A simulator build checks the UIKit bridge.
  On device verify notification launches after termination/WebContent
  eviction, ordinary icon resume, auth failures, account switching, rapid
  successive taps, and that the app stays visible in the app switcher and
  under Control Center and Notification Center.

### Task dependency recipe compatibility

- The optional cache `taskDependencyRecipe` argument adds reciprocal optimistic
  replay without changing the mutation request.
- Older native hosts ignore it and use the server's task-state response for
  settlement-time repair; reciprocal links and Blocked state update after
  confirmation instead of optimistically.
- Keep the durable source envelope at version 3: its decoder ignores additive
  fields, so rollback can still read queued commands.
- No floor raise, no native release: use `skip-ios-update`.

### Email Trash restore snapshot compatibility

- The optional `emailTrashRestore` field on the cache enqueue result is
  additive. Older native hosts omit it, so newer bundles keep the pre-Trash
  read and server-confirmation fallback; older bundles ignore it from newer
  hosts.
- Mutation request and durable queue format unchanged. No floor raise, no App
  Store release: use `skip-ios-update`.

### CRM cache command compatibility

- New bundles use `current_authority` and `transition_authority` to observe and
  retire the cache's session generation. Response writes carry the generation
  captured before their request; a supplied stale generation is rejected under
  the shared owner lock. Reads and watches need no proof or admission claim.
- Older bundles omit the optional `generation` argument; the new native plugin
  preserves the deployed cache contract for those calls, including writes. The
  native plugin regression exercises the old bundle's argument shape.
- This preserves the older production bundle's command contract on a newer
  binary during rollback, with one known limitation: queue inspection removes
  copied optimistic data from legacy queued `SaveEmailDraft` entries for every
  caller. Authored command variables remain, but an older bundle may lose its
  optimistic draft display or recovery data. The minimum native build protects
  only the reverse combination.
- Older bundles do not gain CRM cache retirement from new native code alone.
- The account-change-style denial clear keeps this contract: new bundles work
  with installed binaries, which keep selective retirement until a store
  release includes the shared engine change. Web workers get the full clear
  with the bundle. See
  [CRM email privacy](../../../docs/CRM_EMAIL_PRIVACY.md#member-access).

## What counts as native code

- **`apps/web/tauri`**, minus what never reaches the iOS binary:
  - Android-only paths by Tauri's naming convention (a path component
    `android`, `android_*`, `android.*` or `*.android.*`: the `android_*`
    plugins, every `android/` directory, `android.rs`,
    `tauri.android.conf.json`, …);
  - `desktop-release.json`, `.helix/`, Markdown docs;
  - desktop, macOS, Linux, and Windows-only paths.
- **A bump of the client cache wasm package version** in
  `crates/local_cache/cache_wasm/Cargo.toml`. The app compiles the cache crates
  (`crates/local_cache/cache_core`, `cache-turso`, and their dependencies)
  natively through the GraphQL cache plugin, so a cache change reaches iOS only
  through the App Store. Instead of treating every cache-crate edit as native,
  the gate uses the version bumped when a cache change must ship: a PR that
  moves it (compared with the base branch on the merge ref) is native, and the
  version is part of the provenance hash, so a build satisfies the gate only
  for the version it was built with. The Android gate and release apply the
  same rule via `scripts/android-native.mjs`.
- The hash recipe is defined once in
  `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ios_native_tree.sh`
  and mirrored in `scripts/ios-app-store.mjs`; the gate's change detection uses
  the same exclusions and version comparison.

## Several native PRs at once

Two PRs bumped from the same `main` get the same version + build, so each
uploaded build is stamped with a hash of the native code it was built from (in
its TestFlight "What to Test" text). The checks:

- **Collision** (release workflow, before building): the marketing version must
  be above the latest App Store release; a build at or above the PR's number
  with a different stamp (another PR, or a hand release) fails with "re-bump".
  The PR's own earlier upload (same version, same stamp) is a retry: the
  release skips the build and goes straight to submit.
- **Up to date** (release workflow, before building and before submitting): the
  head's native tree must equal the PR merge result's. A head lacking native
  code `main` gained since branching would pass App Review but never the gate,
  so the release refuses and lists the native files `main` changed. Fix: merge
  `main`, bump, re-add the label. With no merge result (conflict, or not
  computed yet) it compares `main`'s native tree with the PR's branch point: if
  `main`'s native code hasn't moved, merging can only carry the PR's own, and
  the release proceeds whatever files conflict.
- **Approval** (the gate): the approved build's stamp must equal the native
  tree of the PR's **current merge result**, fetched through the API so a job
  re-run evaluates today's `main`. Native commits pushed after the release,
  native code that landed on `main` since (merge `main` into the PR), or
  another PR's build sharing the numbers all fail with "bump and re-release":
  the floor the merge sets must describe a build that really contains `main`'s
  native code. Web-only and Android-only commits don't change the hash.
  Any merge to `main` touching iOS native code while a release is in review
  (even a `skip-ios-update` one) changes the hash, so that release must be
  bumped and redone after merging `main`.
- **One version in flight**: App Store Connect allows one iOS version from
  review until release, so a second PR's `submit` fails naming the blocking
  version. An approved version stays in flight until the next prod deploy
  releases it. Once it ships (or is removed in App Store Connect), remove and
  re-add `ios-update`; the uploaded build is reused. A rejected or abandoned
  submission blocks everyone until someone removes it from review.

Net effect: native PRs ship through Apple one at a time, each with its own
number; the first to release wins its number and the others are told to
re-bump at the earliest check that can know. The next native PR can submit
only after the prod deploy that releases the previous one.

## Pushing to a PR after the label

The label means "release this and merge it when Apple approves".

- **Web-only commits** need nothing: the native tree is unchanged, the gate
  stays green, and the reviewed build's embedded bundle is replaced OTA after
  the merge.
- **Native commits** make the uploaded build stale (a stale approved build
  would block the next submission). `iOS Release Drift`
  (`.github/workflows/ios-release-drift.yml`) runs on every push to a labeled
  PR and, when `apps/web/tauri` changed, cancels any release run still
  building, withdraws the submission from review (API equivalent of "Remove
  from Review"), removes `ios-update`, and comments.
- A native push to a PR that conflicts with `main` (no `pull_request` run) is
  caught by the watcher within half an hour: it compares the in-flight build's
  stamp with the head's native code and withdraws the same way.
- The release itself refuses to submit if the native tree moved while it was
  building, on the PR or on `main`.
- To continue: bump (marketing version stays, build moves), commit, push,
  re-add the label; `submit` takes over the withdrawn version record, so no App
  Store Connect visit is needed.
- If Apple already approved the stale build, nothing can be withdrawn. It is
  held, so it never goes live on its own (prod deploy releases only the version
  + build committed on `main`), but it blocks the next submission: the comment
  asks you to remove it in App Store Connect (Developer Reject) before
  re-adding the label. A version created before releases were held may still
  release on approval; the comment then says it is going live, and the
  follow-up release should ship as soon as possible.

## Credentials note

- The gate and the watcher run `ios-app-store.mjs` from the PR's own merge
  result with the release's App Manager key on every same-repo PR with native
  changes (fork PRs get no secrets and fail the gate closed), so a
  collaborator branch could drive App Store Connect with that key.
- If that matters, give the gate a second, Developer-role key in Doppler (reads
  suffice for `status`); the watcher's `withdraw` and the prod deploy's
  `publish` need App Manager.

## Manual / TestFlight-only releases

- `just ios-release`: full local build + TestFlight upload without Xcode UI;
  bumps only the build number. Run it from the Nix dev shell (same toolchain
  split as `just ios-build`, `scripts/ios-native-env.sh`).
- **Commit the bumped number** however you release: the automated flow treats
  the committed build number as the newest native code, and `just ios-bump`
  catches an uncommitted one only when it can ask App Store Connect.
- Credentials: header of `scripts/ios-release.sh`
  (`doppler run --project ios-release --config prd -- just ios-release` covers
  them). App Store Connect commands: `scripts/ios-app-store.mjs` (`wait-build`,
  `submit`, `status`, `publish`).
- `submit` holds the approved version for release; `publish` releases only the
  committed version + build, so a held version whose build number was moved by
  a hand release must be released from App Store Connect.
- `just ios-build` and `just ios-release` export frontend traces and logs to
  the production OTLP proxy (`ios_production_telemetry` in
  `scripts/ios-native-env.sh`); set `VITE_OTEL_EXPORTER_URL` and
  `VITE_OTEL_ENV` to send them elsewhere.

## Xcode version

- Every iOS build compiles with Xcode 27.1 and the iOS 27.1 SDK: the layout
  plugin calls iOS 27.1 UIKit APIs that older SDKs reject at compile time.
  Build hand releases with Xcode 27.1 too (`xcode-select` or `DEVELOPER_DIR`;
  `scripts/ios-native-env.sh` honors either).
- CI pins it in `IOS_XCODE_VERSION`
  (`tooling/xtask/crates/xtask_workflows/src/workflows/steps.rs`).
- The `ios-update` release and the `ios-preview` build run on Namespace's macOS
  Tahoe slim image (`Runner::MacOsTahoeArm`), which installs several Xcodes side
  by side. Their first step, **Select Xcode 27.1**, selects it with
  `xcode-select`, sets `DEVELOPER_DIR` for later steps, and fails with the
  installed list if the image lacks it.
- Inside `nix develop`, `DEVELOPER_DIR` points at Nix's macOS SDK, so the iOS
  toolchain split reads the `xcode-select` choice instead.
- To move to a newer Xcode: find a Namespace image that ships it (image feed),
  change the constant (and the runner if needed), run `cargo x workflows`.

## One-time repository setup

- **Labels**: create `ios-update` and `skip-ios-update`.
- **Branch protection**: nothing; the gate is a job of the web app PR checks and
  the already-required `CI gate` fails when it fails.
- **Doppler project `ios-release`, config `prd`** (same shape as
  `macos-release/prd`, used for desktop notarization; that key has only the
  Developer role, which cannot submit for review, hence a separate key):
  - `APPLE_API_KEY_ID`, `APPLE_API_ISSUER`, `APPLE_API_PRIVATE_KEY`: an App
    Store Connect team API key with the **App Manager** role (Users and Access
    → Integrations → Team Keys) and the contents of its `AuthKey_<ID>.p8`.
  - Optional `APPLE_DISTRIBUTION_CERTIFICATE_BASE64` /
    `APPLE_DISTRIBUTION_CERTIFICATE_PASSWORD`: a base64-encoded Apple
    Distribution `.p12`. Without it the release relies on Xcode cloud signing
    through the API key. With it, the runner imports the identity and
    `prepare-signing` downloads (or creates) an App Store provisioning profile
    for every target, including both extensions, using that certificate;
    export uses manual signing so Xcode doesn't request a cloud certificate.
    The key needs access to Certificates, Identifiers & Profiles. Profiles are
    reused until expired or invalid; replacing the certificate creates matching
    profiles on the next run. Temporary project/export settings are restored
    after the build, including on failure. For local manual signing, import the
    `.p12` into Keychain and set `APPLE_DISTRIBUTION_CERTIFICATE_PATH` and its
    password.
- **GitHub secrets**:
  - `IOS_RELEASE_DOPPLER_TOKEN`: Doppler service token with read access to
    `ios-release/prd`, used by the iOS workflows.
  - `POSTHOG_API_KEY` (already present): embedded as `VITE_POSTHOG_API_KEY` in
    the release build.

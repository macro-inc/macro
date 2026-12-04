# desktop-cef

macOS Chromium (CEF) build notes and debugging recipes. See `AGENTS.md` for
architecture scope and invariants, and `../src-tauri/README.md` for native
updates, cookies, and crash reports.

## Driving a local build over CDP

To reproduce a frontend bug in Chromium as the macOS app runs it, launch a dev
build against a Vite server and connect Playwright via `connectOverCDP`:

1. Patch `src/main.rs` locally (**never commit**) so the runtime listens for CDP
   and isolates its cache from the installed app:
   - `.remote_debugging(tauri_runtime_cef::RemoteDebugging::Port { port: 9334, allowed_origins: vec![] })`
   - `.root_cache_path("<scratch dir>")` on the `Cef` builder.
2. `echo development > ../src-tauri/.macro-tauri-env` (gitignored; otherwise
   `build.rs` expects a built `dist/`).
3. From `apps/web/tauri/desktop-cef`, fetch Cargo's git dependencies so the
   `macro-cef` Tauri checkout exists: `cargo fetch`.
4. Build the `macro-cef` Tauri CLI once from cargo's checkout
   (`~/.cargo/git/checkouts/tauri-*/9284281`):
   `RUSTUP_TOOLCHAIN=1.95.0 cargo build --release -p tauri-cli`. Put `ninja` on
   `PATH` (`nix shell nixpkgs#ninja`) and point `CEF_PATH` at a disk with room.
5. Run from `apps/web/tauri/desktop-cef`:
   ```sh
   RUSTUP_TOOLCHAIN=1.95.0 <cli>/cargo-tauri dev --no-watch \
     -c '{"identifier":"com.macro.app.<name>","productName":"Macro <name>","build":{"beforeDevCommand":"","devUrl":"http://localhost:3009/<page>"}}'
   ```
   A distinct `identifier` avoids colliding with the installed app's Application
   Support data and single-instance lock. Only `localhost:3000`–`3009`
   (`ALLOWED_DOMAINS` in `../src-tauri/src/lib.rs`) render inside the webview;
   backend-free `browser-test/*.html` fixtures work with no sign-in.
6. Attach via `chromium.connectOverCDP('http://127.0.0.1:9334')`. CDP enters
   Chromium's renderer input pipeline directly and skips AppKit event timing.

## Bumping CEF with proprietary codecs

Releases embed CEF built with H.264/HEVC/AAC codecs, pinned per architecture in
`cef-codecs.json` (`assets.aarch64`, `assets.x86_64`) and consumed by
`nix/tauri-desktop.nix`. `checks/checks/python/cef_codecs_version.py` (`just
checks`) enforces that `cefVersion` matches the `cef` crate in `Cargo.lock`.

1. On a PR bumping `cef`, update `cefVersion`, `cefCommit` (`g<hash>`),
   Chromium branch, `releaseTag`, and per-arch `asset` in `cef-codecs.json` with
   empty `sha256` strings (empty `sha256` falls back to codec-less CDN CEF with
   a warning).
2. Run the `Build CEF with codecs` workflow (`build_cef_codecs.yml`) — one
   multi-hour job per architecture (x86_64 cross-compiles on the large macOS
   runner).
3. Copy each published `sha256` from the run summary into `cef-codecs.json`.
   Release tags build Intel only once `assets.x86_64.sha256` is pinned
   (`decide_intel_desktop.sh`).

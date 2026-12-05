set -euo pipefail

# Builds the per-user NSIS installer with the runner's MSVC toolchain, from
# the frontend and release identity the Linux job handed over (windows-input/)
# and the macrod the previous step built. tauri.windows.conf.json holds the
# Windows settings; windows-input/tauri.release.json the release identity
# (version, updater feed and key), as Nix supplies them on macOS and Linux.

target=x86_64-pc-windows-msvc
app=apps/web/tauri/src-tauri
export SQLX_OFFLINE=true

rm -rf apps/web/dist
cp -R windows-input/dist apps/web/dist
cp windows-input/desktop-release.json apps/web/tauri/desktop-release.json
printf production > "$app/.macro-tauri-env"
# Tauri's sidecar naming: the bundler strips the triple when installing it.
mkdir -p "$app/binaries"
cp "target/$target/release/macrod.exe" "$app/binaries/macrod-$target.exe"

# The same tauri-cli release nixpkgs bundles the AppImage with.
cargo install tauri-cli --version "=$TAURI_CLI_VERSION" --locked --root "$RUNNER_TEMP/tauri-cli"
# RUNNER_TEMP is a Windows path (D:\a\_temp), whose drive colon would split
# a bash PATH entry; cargo then finds no `tauri` subcommand.
PATH="$(cygpath -u "$RUNNER_TEMP")/tauri-cli/bin:$PATH"
export PATH

signing_config=$(cygpath -u "$TAURI_SIGNING_CONFIG")
configs=(--config "$(cygpath -w "$PWD/windows-input/tauri.release.json")" --config "$TAURI_SIGNING_CONFIG")
# Only the unsigned smoke build opens WebView2's DevTools port (see
# build_windows_frontend.sh). Nothing else that is merged may open it, so a
# build that can be signed or published never does.
for config in "$app/tauri.conf.json" "$app/tauri.windows.conf.json" windows-input/tauri.release.json "$signing_config"; do
  # grep cannot tell a missing file from one without the switch.
  if [ ! -f "$config" ]; then
    echo "Missing Tauri config $config" >&2
    exit 1
  fi
  if grep -q remote-debugging "$config"; then
    echo "$config opens the WebView2 DevTools port" >&2
    exit 1
  fi
done
devtools=windows-input/tauri.devtools.json
if [ -f "$devtools" ]; then
  if grep -q signCommand "$signing_config"; then
    echo "A signed build never opens the WebView2 DevTools port" >&2
    exit 1
  fi
  configs+=(--config "$(cygpath -w "$PWD/$devtools")")
fi
(
  cd "$app"
  cargo tauri build --verbose --no-bundle "${configs[@]}"
  # The bundler downloads NSIS and its Tauri plugin from GitHub releases on a
  # fresh runner, and a dropped download fails the bundle. Bundling again
  # reuses the build above, so retry it before failing the job.
  attempts=3
  for attempt in $(seq "$attempts"); do
    if cargo tauri bundle --verbose --bundles nsis "${configs[@]}"; then
      break
    fi
    if [ "$attempt" -eq "$attempts" ]; then
      echo "Bundling the installer failed $attempts times" >&2
      exit 1
    fi
    echo "Bundling the installer failed (attempt $attempt of $attempts); retrying" >&2
    sleep $((attempt * 30))
  done
)

version=$(cat windows-input/version)
shopt -s nullglob
installers=(apps/web/tauri/target/release/bundle/nsis/*-setup.exe)
if [ "${#installers[@]}" -ne 1 ]; then
  echo "Expected one NSIS installer, found ${#installers[@]}" >&2
  find apps/web/tauri/target/release/bundle -maxdepth 2 >&2 || true
  exit 1
fi
rm -rf artifacts
mkdir -p artifacts
cp "${installers[0]}" "artifacts/Macro-$version-x86_64-windows-setup.exe"
cp windows-input/desktop-release.json artifacts/windows-x86_64.release.json
(cd artifacts && sha256sum -- *.exe > macro-windows-SHA256SUMS)
echo "INSTALLER=$(cygpath -w "$PWD/artifacts/Macro-$version-x86_64-windows-setup.exe")" >> "$GITHUB_ENV"

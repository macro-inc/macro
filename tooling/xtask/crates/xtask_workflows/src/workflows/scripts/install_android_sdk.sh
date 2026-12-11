set -euo pipefail
# GitHub's hosted ubuntu image ships JDK 21 and an Android SDK with
# cmdline-tools. Namespace runners have neither: there JDK 21 comes from the
# flake's nixpkgs (needs Setup Nix first) and the cmdline-tools from Google,
# pinned by checksum, into a fresh SDK root.
if [[ -n "${JAVA_HOME_21_X64:-}" ]]; then
  JAVA_HOME="$JAVA_HOME_21_X64"
else
  JAVA_HOME=$(nix build --inputs-from . nixpkgs#jdk21_headless --no-link --print-out-paths)
fi
export JAVA_HOME
export PATH="$JAVA_HOME/bin:$PATH"

if [[ -z "${ANDROID_HOME:-}" || ! -x "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" ]]; then
  ANDROID_HOME="$RUNNER_TEMP/android-sdk"
  zip="$RUNNER_TEMP/android-cmdline-tools.zip"
  curl --fail --silent --show-error --location --retry 5 --retry-all-errors \
    --output "$zip" "https://dl.google.com/android/repository/commandlinetools-linux-${CMDLINE_TOOLS_BUILD}_latest.zip"
  echo "${CMDLINE_TOOLS_SHA256}  $zip" | sha256sum --check
  rm -rf "$ANDROID_HOME"
  mkdir -p "$ANDROID_HOME/cmdline-tools"
  if command -v unzip >/dev/null; then
    unzip -q "$zip" -d "$ANDROID_HOME/cmdline-tools"
  else
    nix run --inputs-from . nixpkgs#unzip -- -q "$zip" -d "$ANDROID_HOME/cmdline-tools"
  fi
  mv "$ANDROID_HOME/cmdline-tools/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"
  rm -f "$zip"
  # Licenses: GitHub's image has them accepted already.
  yes | "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" --licenses >/dev/null || true
fi

"$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" \
  'platforms;android-36' 'build-tools;36.0.0' "ndk;${NDK_VERSION}"
{
  echo "JAVA_HOME=$JAVA_HOME"
  echo "ANDROID_HOME=$ANDROID_HOME"
  echo "ANDROID_SDK_ROOT=$ANDROID_HOME"
  echo "NDK_HOME=$ANDROID_HOME/ndk/${NDK_VERSION}"
} >> "$GITHUB_ENV"

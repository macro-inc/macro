#!/usr/bin/env bash
# install.sh in fresh homes, one per login shell: macrod must resolve in a new
# shell, a second run must not add the PATH line again, and --no-modify-path
# must leave startup files alone. Installs from a directory mirror.
#
#   installer_test.sh RELEASES_DIR TAG   (INSTALLER_TEST_SHELLS="bash zsh" to pick)
set -euo pipefail

releases=$(cd "$1" && pwd)
tag=$2
here=$(cd "$(dirname "$0")" && pwd)
installer="$here/../install/install.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mirror="$work/mirror"
mkdir -p "$mirror"
cp "$releases"/macrod-"$tag"-* "$mirror/"
printf '{"tag_name": "%s", "assets": []}\n' "$tag" >"$mirror/latest.json"

marker="# Added by the macrod installer"
# The caller's PATH, which must not already contain the install folder.
base_path=$PATH
failures=0
fail() {
  echo "FAIL: $*" >&2
  failures=$((failures + 1))
}

# Run the installer as a user of $1 with a fresh home; prints the home.
install_for() {
  local shell=$1
  shift
  local home="$work/home-$shell-$RANDOM"
  mkdir -p "$home"
  if [ -n "${PRE_CREATE_CLAUDE_DIR:-}" ]; then
    mkdir -p "$home/.claude"
  fi
  env -i HOME="$home" PATH="$base_path" SHELL="/bin/$shell" \
    MACROD_UPDATE_SOURCE="$mirror" \
    MACROD_NO_MODIFY_PATH="${MACROD_NO_MODIFY_PATH:-}" \
    MACROD_NO_SERVICE="${MACROD_NO_SERVICE:-}" \
    MACROD_NO_SETUP_MCP="${MACROD_NO_SETUP_MCP:-}" \
    sh "$installer" "$@" >"$home.log" 2>&1 ||
    { cat "$home.log" >&2; fail "$shell: install.sh failed"; }
  echo "$home"
}

# What `macrod` resolves to in a new interactive shell of that kind.
resolve_in_new_shell() {
  local shell=$1 home=$2
  case "$shell" in
    bash) env -i HOME="$home" PATH="$base_path" TERM=dumb "$(command -v bash)" -ic 'command -v macrod' 2>/dev/null ;;
    # A login shell too: macOS Terminal starts those.
    bash-login) env -i HOME="$home" PATH="$base_path" TERM=dumb "$(command -v bash)" -lc 'command -v macrod' 2>/dev/null ;;
    zsh) env -i HOME="$home" PATH="$base_path" TERM=dumb "$(command -v zsh)" -ic 'command -v macrod' 2>/dev/null ;;
    fish) env -i HOME="$home" PATH="$base_path" TERM=dumb "$(command -v fish)" -c 'command -v macrod' 2>/dev/null ;;
  esac
}

# Every line of every startup file the installer may touch.
startup_lines() {
  { cat "$1"/.bashrc "$1"/.bash_profile "$1"/.zshrc "$1"/.config/fish/conf.d/macrod.fish 2>/dev/null || true; } | wc -l | tr -d ' '
}

for shell in ${INSTALLER_TEST_SHELLS:-bash zsh fish}; do
  if ! command -v "$shell" >/dev/null 2>&1; then
    fail "$shell is not installed here"
    continue
  fi
  # Avoid mutating the host macOS GUI launchd session during isolated PATH checks.
  if [ "$(uname -s)" = Darwin ]; then
    home=$(MACROD_NO_SERVICE=1 install_for "$shell")
  else
    home=$(install_for "$shell")
  fi
  expected="$home/.local/bin/macrod"
  resolved=$(resolve_in_new_shell "$shell" "$home" || true)
  [ "$resolved" = "$expected" ] || fail "$shell: a new shell resolves macrod to '$resolved', not $expected"
  if [ "$shell" = bash ] && [ "$(uname -s)" = Darwin ]; then
    resolved=$(resolve_in_new_shell bash-login "$home" || true)
    [ "$resolved" = "$expected" ] || fail "bash login: resolves macrod to '$resolved'"
  fi
  [ "$("$expected" --version)" = "macrod $tag" ] || fail "$shell: wrong version installed"

  # A second run (an update by hand) changes nothing.
  before=$(startup_lines "$home")
  if [ "$(uname -s)" = Darwin ]; then
    env -i HOME="$home" PATH="$base_path" SHELL="/bin/$shell" MACROD_UPDATE_SOURCE="$mirror" MACROD_NO_SERVICE=1 sh "$installer" >"$home.second.log" 2>&1 ||
      fail "$shell: second install failed"
  else
    env -i HOME="$home" PATH="$base_path" SHELL="/bin/$shell" MACROD_UPDATE_SOURCE="$mirror" sh "$installer" >"$home.second.log" 2>&1 ||
      fail "$shell: second install failed"
  fi
  after=$(startup_lines "$home")
  [ "$before" = "$after" ] || fail "$shell: the second run changed startup files ($before -> $after lines)"
  count=$({ cat "$home"/.bashrc "$home"/.zshrc "$home"/.config/fish/conf.d/macrod.fish 2>/dev/null || true; } | grep -cF "$marker" || true)
  [ "$count" = 1 ] || fail "$shell: $count PATH entries in the primary startup file"
  grep -q "already adds" "$home.second.log" || fail "$shell: the second run did not say it changed nothing"
  echo "ok $shell: $(grep -h '^Added' "$home.log" | tr '\n' ' ')"
done

home=$(install_for bash --no-modify-path --no-service --no-setup-mcp)
[ ! -e "$home/.bashrc" ] || fail "--no-modify-path wrote $home/.bashrc"
[ ! -e "$home/.config/systemd/user/macrod.service" ] || fail "--no-service wrote systemd unit"
[ ! -e "$home/Library/LaunchAgents/com.macro.macrod.plist" ] || fail "--no-service wrote launchd plist"
home=$(MACROD_NO_MODIFY_PATH=1 MACROD_NO_SERVICE=1 MACROD_NO_SETUP_MCP=1 PRE_CREATE_CLAUDE_DIR=1 install_for zsh)
[ ! -e "$home/.zshrc" ] || fail "MACROD_NO_MODIFY_PATH wrote $home/.zshrc"
[ ! -e "$home/.config/systemd/user/macrod.service" ] || fail "MACROD_NO_SERVICE wrote systemd unit"
[ ! -e "$home/Library/LaunchAgents/com.macro.macrod.plist" ] || fail "MACROD_NO_SERVICE wrote launchd plist"
[ ! -e "$home/.claude.json" ] || fail "MACROD_NO_SETUP_MCP wrote $home/.claude.json"
echo "ok --no-modify-path --no-service --no-setup-mcp"

# Verify default MCP setup configures a detected harness when not opted out.
home=$(MACROD_NO_SERVICE=1 PRE_CREATE_CLAUDE_DIR=1 install_for bash --no-modify-path)
[ -f "$home/.claude.json" ] || fail "default install did not configure detected Claude Code"
grep -q '"macrod"' "$home/.claude.json" || fail "default install did not write macrod MCP entry"
[ -f "$home/.claude/skills/macro-rc/SKILL.md" ] || fail "default install did not write /macro-rc skill"
home=$(MACROD_NO_SERVICE=1 PRE_CREATE_CLAUDE_DIR=1 install_for bash --no-modify-path --no-setup-mcp)
[ ! -e "$home/.claude.json" ] || fail "--no-setup-mcp wrote $home/.claude.json"
echo "ok setup-mcp hook and --no-setup-mcp"

if [ "$failures" -gt 0 ]; then
  echo "$failures installer check(s) failed" >&2
  exit 1
fi
echo "all installer checks passed"

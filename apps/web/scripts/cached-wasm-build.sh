#!/usr/bin/env bash
# Runs a wasm package build unless its output is already current: it does
# nothing when the out dir holds a build of the same inputs (input-key.txt),
# and otherwise restores the output from WASM_PKG_CACHE_DIR or, when
# WASM_PKG_HTTP_CACHE=1, from Namespace's HTTP cache, which every node reads,
# before it builds.
#
# Outside CI, WASM_PKG_CACHE_DIR defaults to one directory per machine (the one
# `just stack` uses), so every worktree reuses the packages any of them built
# from the same inputs. CI jobs that want a cache set their own.
#
# PR check jobs keep WASM_PKG_CACHE_DIR on the node's cache volume and opt into
# the HTTP cache. Deploy builds keep it in a GitHub Actions cache, where a run
# on main reads only what main's runs saved, and leave the HTTP cache off: PR
# jobs can write it.
#
# wasm-cache-key.ts computes the key from the workspace crates a wasm32 build of
# the package compiles (`wasm_closures` in .github/workspace-dep-closures.json),
# their slice of Cargo.lock, the root manifest, the toolchain and Nix
# definitions, the shared assets build scripts read, its profile's env and the
# build command.
#
# usage: cached-wasm-build.sh <closure package> <out dir> -- <build command...>
set -euo pipefail

package="$1"
out_dir="$2"
shift 2
if [ "${1:-}" = "--" ]; then
  shift
fi

# CI jobs link native Rust with mold through RUSTFLAGS, which every wasm32
# build inherits, and rust-lld rejects the flag. It reaches a build only on a
# cache miss; the key does not read RUSTFLAGS, so dropping it changes no key.
if [ -n "${RUSTFLAGS:-}" ]; then
  export RUSTFLAGS="${RUSTFLAGS//-C link-arg=-fuse-ld=mold/}"
fi

if [ -z "${WASM_PKG_CACHE_DIR:-}" ] && [ -z "${CI:-}" ]; then
  WASM_PKG_CACHE_DIR="$HOME/.cache/macro-local/wasm-pkgs"
fi

key_of_sources() {
  bun "$(dirname "$0")/wasm-cache-key.ts" "$package" -- "$@"
}
key="$(key_of_sources "$@")"
key_file="$out_dir/input-key.txt"

# A source edited while the build ran leaves output that matches neither key:
# record and store it only when the sources still have the key it started from.
built_from_key() {
  [ "$(key_of_sources "$@")" = "$key" ] && return 0
  echo "$package: sources changed during the build; the next run rebuilds it"
  return 1
}

if [ "$(cat "$key_file" 2>/dev/null)" = "$key" ]; then
  echo "$package: up to date ($key)"
  exit 0
fi
# A build that stops partway must not leave the old key vouching for its output.
rm -f "$key_file"

if [ -z "${WASM_PKG_CACHE_DIR:-}" ]; then
  "$@"
  if built_from_key "$@"; then echo "$key" > "$key_file"; fi
  exit 0
fi

entry="$WASM_PKG_CACHE_DIR/$package-$key"

# Fails, leaving no key file, when the copy does: a parallel build's prune can
# remove an entry while it is read.
restore() {
  rm -rf "$out_dir"
  mkdir -p "$(dirname "$out_dir")"
  cp -a "$1" "$out_dir" || return 1
  echo "$key" > "$key_file"
}

# Keeps a copy on this node's volume. A concurrent job may have stored the same
# key first; that copy wins.
store_locally() {
  mkdir -p "$WASM_PKG_CACHE_DIR"
  # Entries are small and keyed by content; drop ones no build has used for a week.
  find "$WASM_PKG_CACHE_DIR" -mindepth 1 -maxdepth 1 -mtime +7 -exec rm -rf {} + || true
  local tmp
  tmp="$(mktemp -d "$WASM_PKG_CACHE_DIR/.tmp-XXXXXX")"
  cp -a "$1/." "$tmp/"
  # `cp -a` copied the source directory's mtime, which can be old (an existing
  # out dir, an HTTP cache archive). The prune above, in this or a parallel
  # build, and the deploy build read an entry's mtime as when a build last used
  # it.
  touch "$tmp"
  mv -T "$tmp" "$entry" 2>/dev/null || rm -rf "$tmp"
  # A concurrent job's copy won: this build used it too.
  touch -c "$entry"
}

# Touched first, so a parallel build's prune does not count it as unused.
if [ -d "$entry" ] && touch "$entry" 2>/dev/null; then
  if restore "$entry"; then
    echo "$package: unchanged inputs, reusing the cached wasm package ($key)"
    exit 0
  fi
  echo "$package: could not copy the cached wasm package, building ($key)"
fi

# The HTTP cache uses the remote sccache credentials the job configured; forks
# have none. PR jobs write it, as they write the cache volume.
remote=""
if [ "${WASM_PKG_HTTP_CACHE:-}" = 1 ] && [ -n "${SCCACHE_WEBDAV_ENDPOINT:-}" ] \
  && [ -n "${SCCACHE_WEBDAV_TOKEN:-}" ]; then
  remote="$SCCACHE_WEBDAV_ENDPOINT/wasm-pkg/$package-$key.tar.zst"
fi

# The token goes through a config descriptor so it stays out of curl's arguments.
remote_request() {
  curl --fail --silent --show-error --max-time 60 \
    -K <(printf 'header = "Authorization: Bearer %s"\n' "$SCCACHE_WEBDAV_TOKEN") "$@"
}

if [ -n "$remote" ]; then
  fetched="$(mktemp -d)"
  if remote_request "$remote" 2>/dev/null | zstd -d -q 2>/dev/null | tar -xf - -C "$fetched" 2>/dev/null \
    && [ -n "$(ls -A "$fetched")" ]; then
    echo "$package: unchanged inputs, restored the wasm package from the HTTP cache ($key)"
    restore "$fetched"
    store_locally "$fetched"
    rm -rf "$fetched"
    exit 0
  fi
  rm -rf "$fetched"
  echo "$package: not cached, building ($key)"
fi

"$@"
if ! built_from_key "$@"; then
  exit 0
fi
echo "$key" > "$key_file"

if [ -n "$remote" ]; then
  tar -C "$out_dir" -cf - . | zstd -q -3 -T0 | remote_request --upload-file - "$remote" \
    || echo "::warning::$package: could not store the wasm package in the HTTP cache"
fi
store_locally "$out_dir"

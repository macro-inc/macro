#!/usr/bin/env bash
# Checks that //apps/web:all_srcs plus //:web_ignore_files (minus the
# Bazel-built wasm packages) is exactly the tracked files of the trees the web
# tools read: a glob that misses a tracked file, or picks up an untracked one,
# shows up as a diff.
#
# usage: tooling/bazel-experiment/js/check-srcs.sh   (BAZEL: default the launcher)
set -euo pipefail
root="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
\cd "$root"
bazel() { "${BAZEL:-$root/tooling/bazel-experiment/bazel}" "$@"; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

bazel query --output=label 'kind("source file", deps(//apps/web:all_srcs + //:web_ignore_files)) except //bazel/...:*' 2>/dev/null \
  | grep -v '^@' | sed -E 's#^//##; s#^:##; s#:#/#' | sort -u > "$tmp/bazel"
{
  git ls-files apps/web packages services/ai_editing_service | grep -v '^apps/web/tauri/'
  # The root files and the generated cross-tree inputs (bazel/js/web_inputs.bzl):
  # every :web_inputs target, and the files in Rust packages it names directly.
  bazel query --output=label 'labels(srcs, //:web_root_files + //:web_ignore_files + attr(name, "^web_inputs$", //...))
      + kind("source file", labels(srcs, //apps/web:all_srcs))' 2>/dev/null \
    | sed -E 's#^//##; s#^:##; s#:#/#'
} | sort -u > "$tmp/git"
# BUILD files are Bazel's, not the tools'.
grep -v '/BUILD.bazel$' "$tmp/git" > "$tmp/git.f" || true
if diff -u "$tmp/git.f" "$tmp/bazel"; then
  echo "check-srcs: $(wc -l < "$tmp/bazel") files, identical to git ls-files"
else
  echo "check-srcs: //apps/web:all_srcs differs from the tracked files (- git only, + Bazel only)" >&2
  exit 1
fi

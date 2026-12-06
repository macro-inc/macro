#!/bin/sh
# Stand-in for `cargo` inside first-party rustc actions (see RUSTC_ENV in
# defs.bzl). sqlx-macros runs `$CARGO metadata --format-version=1 --no-deps`
# only to read workspace_root, where it looks for the offline query cache.
printf '{"workspace_root":"%s"}\n' "$SQLX_BAZEL_ROOT"

"""Shared values for the generated Rust BUILD files (bazel/rust/gen_build.py)."""

# Crates outside the local stack's dependency closure have no `local` feature
# resolution, so they build only in the `workspace` and `test` profiles.
NOT_IN_LOCAL_STACK = select({
    "//bazel/rust:local": ["@platforms//:incompatible"],
    "//conditions:default": [],
})

# Tests compile with dev-dependencies and the features `cargo test --workspace`
# resolves, so they build only in the `test` profile (which `bazel test` sets).
TEST_PROFILE_ONLY = select({
    "//bazel/rust:test": [],
    "//conditions:default": ["@platforms//:incompatible"],
})

# Environment of every first-party rustc action.
#
# sqlx's query macros read the offline query cache (SQLX_OFFLINE) from
# CARGO_MANIFEST_DIR/.sqlx, then from the workspace root, which they find by
# running `$CARGO metadata`. sqlx_cargo.sh answers that with SQLX_BAZEL_ROOT.
# rules_rust's process wrapper replaces ${pwd} with the action's execution root,
# so the action key holds no absolute path. rustc_env values go through "Make"
# variable expansion first, hence $$.
RUSTC_ENV = {
    "CARGO": "$${pwd}/bazel/rust/sqlx_cargo.sh",
    "SQLX_BAZEL_ROOT": "$${pwd}",
    "SQLX_OFFLINE": "true",
}

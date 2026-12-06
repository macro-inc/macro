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

# Run-time environment of every test. Tests run from the runfiles root, which
# is the workspace root insta resolves snapshot paths (file!()) against; a
# failed snapshot doesn't write a .snap.new into the runfiles tree.
TEST_ENV = {
    "INSTA_UPDATE": "no",
    "INSTA_WORKSPACE_ROOT": ".",
}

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

# Added to RUSTC_ENV for test binaries. Tests' own queries have no .sqlx
# entries (they compile against a live database, as `cargo test` does), so with
# --config=testdb the macros check them against DATABASE_URL (a Make variable:
# --define=DATABASE_URL=...). Libraries stay offline, so their outputs are the
# same with and without a database. The schema isn't an input Bazel sees: test
# binaries built this way depend on the database they were built against.
TEST_RUSTC_ENV = select({
    "//bazel/rust:sqlx_online": {
        "DATABASE_URL": "$(DATABASE_URL)",
        "SQLX_OFFLINE": "false",
    },
    "//conditions:default": {},
})

"""The wasm-pack packages `bun run dev:prepare` builds (apps/web/justfile
`build-*-wasm` recipes), one entry per `wasm_closures` package in
.github/workspace-dep-closures.json.

`out` is the package's directory under apps/web; `target` its CARGO_TARGET_DIR
name. Keep the build arguments in step with the justfile recipe: the content key
hashes the recipe's command, so a match means the key equals CI's.
"""

_SIMD = "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS=-C target-feature=+simd128"

def _pkg(crate, out, target, profile, env = [], cargo_args = []):
    return {
        "cargo_args": cargo_args,
        "crate": crate,
        "env": env,
        "out": out,
        "profile": profile,
        "target": target,
    }

WASM_PACKAGES = {
    "agent_fold": _pkg("crates/folds/agent_fold", "src/lib/core/agent-fold/wasm", "agent-fold-wasm", ["--release"], cargo_args = ["--", "--no-default-features"]),
    "ai_engine": _pkg("crates/ai_engine", "src/lib/core/ai-engine/wasm", "ai-engine-wasm", ["--profile", "ai-engine-wasm"], env = [_SIMD]),
    "cache-wasm": _pkg("crates/client/cache-wasm", "src/lib/graphql-cache/wasm", "cache-wasm", ["--release"]),
    "database_sql": _pkg("crates/database_sql", "src/lib/core/database-sql/wasm", "database-sql-wasm", ["--release"]),
    "docx_engine": _pkg("crates/docx_engine", "src/lib/core/docx-engine/wasm", "docx-engine-wasm", ["--release"], env = [_SIMD]),
    "fig_engine": _pkg("crates/fig_engine", "src/lib/core/fig-engine/wasm", "fig-engine-wasm", ["--profile", "fig-engine-wasm"], env = [_SIMD]),
    "natural_time": _pkg("crates/natural_time", "src/lib/core/natural-time/wasm", "natural-time-wasm", ["--release"]),
    "password_import_wasm": _pkg("crates/password_import_wasm", "src/lib/core/password-import/wasm", "password-import-wasm", ["--release"]),
    "pptx_engine": _pkg("crates/pptx_engine", "src/lib/core/pptx-engine/wasm", "pptx-engine-wasm", ["--release"], env = [_SIMD]),
    "psd_engine": _pkg("crates/psd_engine", "src/lib/core/psd-engine/wasm", "psd-engine-wasm", ["--profile", "psd-engine-wasm"], env = [_SIMD]),
}

def recipe_command(pkg, web):
    """The argv cached-wasm-build.sh receives from the justfile recipe, with
    apps/web at `web`."""
    p = WASM_PACKAGES[pkg]
    return (
        ["env", "CARGO_TARGET_DIR=%s/../../target/%s" % (web, p["target"])] + p["env"] +
        ["wasm-pack", "build", "%s/../../%s" % (web, p["crate"]), "--target", "web"] + p["profile"] +
        ["--out-dir", "%s/%s" % (web, p["out"])] + p["cargo_args"]
    )

"""The local-stack binary set, read from xtask's inventory so it cannot drift.

`just run_local` builds every non-opt-in `RustService` in
tooling/xtask/crates/xtask_local/src/local/inventory.rs with one
`cargo build --bin ... --features <pkg>/<feature>,...` (see
`build_args` in .../build/cargo_build.rs). This module reproduces exactly that
argument list, so the benchmark's "local-stack build" is the build run_local
does, minus xtask's own compile, the dependency-cache seed, and `--timings`.
"""

import re
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
INVENTORY = REPO / "tooling/xtask/crates/xtask_local/src/local/inventory.rs"

# Mirrors RustService::local_features; checked against the source below.
LOCAL_FEATURES = {
    "authentication_service": ["return_passwordless_code", "no_rate_limit"],
    "search_processing_service": ["no_pdf"],
}


def stack_bins(inventory: Path = INVENTORY) -> list[tuple[str, str]]:
    """(cargo_bin, package) for every non-opt-in service, in inventory order."""
    src = inventory.read_text()
    body = src[src.index("pub const RUST_SERVICES") :]
    out = []
    for block in re.findall(r"RustService \{(.*?)\n    \},", body, re.S):
        cargo_bin = re.search(r'cargo_bin: "([^"]+)"', block).group(1)
        package = re.search(r'package: "([^"]+)"', block).group(1)
        opt_in = re.search(r"opt_in: (true|false)", block).group(1) == "true"
        if not opt_in:
            out.append((cargo_bin, package))
    if not out:
        raise SystemExit(f"no services parsed from {inventory}")
    feats = src[src.index("fn local_features") : src.index("pub const RUST_SERVICES")]
    for bin_name, wanted in LOCAL_FEATURES.items():
        listed = re.search(rf'"{bin_name}" => &\[([^\]]*)\]', feats)
        got = re.findall(r'"([^"]+)"', listed.group(1)) if listed else []
        if got != wanted:
            raise SystemExit(f"local_features drifted for {bin_name}: {got} != {wanted}")
    return out


def cargo_build_args() -> list[str]:
    """The `cargo build` arguments run_local passes (without `--timings`)."""
    bins = stack_bins()
    args = []
    for cargo_bin, _ in bins:
        args += ["--bin", cargo_bin]
    pkg_of = dict(bins)
    feats = [f"{pkg_of[b]}/{f}" for b, fs in LOCAL_FEATURES.items() if b in pkg_of for f in fs]
    if feats:
        args += ["--features", ",".join(feats)]
    return args


if __name__ == "__main__":
    print(" ".join(cargo_build_args()))

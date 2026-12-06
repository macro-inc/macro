#!/usr/bin/env python3
"""Write .bazelrc.user: this machine's Bazel state paths and the Nix toolchain environment.

The checked-in .bazelrc stays machine-neutral and try-imports .bazelrc.user, which
holds everything that names a path on this machine:

- where Bazel keeps its output root, disk cache and repository cache, and
- the environment of the repository's Nix dev shell (`nix print-dev-env .#default`)
  that the cargo build gets: PATH with gcc, mold, cmake and pkg-config, and the
  NIX_* variables the gcc and ld wrappers read for include paths, -L paths and
  hardening flags.

Build scripts get it as action env (exec and target configurations); rustc gets it
through rules_rust's extra_rustc_env settings, since rustc actions start from an
empty environment and the gcc wrapper it links with needs it.

Values that differ between worktrees of the same commit would split the shared
disk cache, so the dev shell's per-worktree `-rpath <worktree>/outputs/out/lib` is
dropped and its derivation-specific `-frandom-seed=<hash>` becomes a constant.
Every other value is a /nix/store path, the same on any machine with this
flake.lock.

The dev shell environment is cached per hash of the flake inputs, and pinned as a
Nix profile under the state directory so garbage collection can't remove paths the
Bazel cache keys name.
"""

import argparse
import hashlib
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
from pathlib import Path

# Bumped when the cached dev shell environment changes shape, to invalidate it.
VERSION = "3"

# Variables of the dev shell build actions see. PATH is filtered separately.
PASS = [
    "AWS_LC_SYS_CMAKE_BUILDER",
    "BINDGEN_EXTRA_CLANG_ARGS",
    "CFLAGS_x86_64_unknown_linux_gnu",
    "CMAKE_INCLUDE_PATH",
    "CMAKE_LIBRARY_PATH",
    "CXXFLAGS_x86_64_unknown_linux_gnu",
    "LD_LIBRARY_PATH",
    "LIBCLANG_PATH",
    "NIXPKGS_CMAKE_PREFIX_PATH",
    "NIX_BINTOOLS",
    "NIX_BINTOOLS_WRAPPER_TARGET_HOST_x86_64_unknown_linux_gnu",
    "NIX_CC",
    "NIX_CC_WRAPPER_TARGET_HOST_x86_64_unknown_linux_gnu",
    "NIX_CFLAGS_COMPILE",
    "NIX_ENFORCE_NO_NATIVE",
    "NIX_HARDENING_ENABLE",
    "NIX_LDFLAGS",
    "NIX_PKG_CONFIG_WRAPPER_TARGET_TARGET_x86_64_unknown_linux_gnu",
    "NIX_STORE",
    "OPENSSL_NO_VENDOR",
    "PKG_CONFIG_PATH",
    "PKG_CONFIG_PATH_FOR_TARGET",
    "SOURCE_DATE_EPOCH",
]


def inputs_hash(repo: Path) -> str:
    h = hashlib.sha256(VERSION.encode())
    files = [repo / "flake.lock", repo / "flake.nix"]
    files += sorted((repo / "nix").rglob("*.nix"))
    for f in files:
        h.update(str(f.relative_to(repo) if f.is_relative_to(repo) else f.name).encode())
        h.update(f.read_bytes())
    return h.hexdigest()[:20]


def dev_env(repo: Path, state: Path) -> dict:
    key = inputs_hash(repo)
    cache = state / "devenv" / f"{key}.json"
    if cache.exists():
        return json.loads(cache.read_text())
    cache.parent.mkdir(parents=True, exist_ok=True)
    print(f"bazelrc_user: evaluating the Nix dev shell ({key})", file=sys.stderr)
    out = subprocess.run(
        ["nix", "print-dev-env", "--json", "--profile", str(state / "devenv" / f"profile-{key}"), f"{repo}#default"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    variables = {
        name: v["value"]
        for name, v in json.loads(out)["variables"].items()
        if v.get("type") == "exported" and isinstance(v.get("value"), str)
    }
    write_atomic(cache, json.dumps(variables, sort_keys=True))
    return variables


def write_atomic(path: Path, content: str) -> None:
    """Replace a file whole, so a concurrent reader never sees half of it."""
    tmp = path.with_name(f".{path.name}.{os.getpid()}.tmp")
    try:
        tmp.write_text(content)
        os.replace(tmp, path)
    finally:
        tmp.unlink(missing_ok=True)


def clean(name: str, value: str, repo: Path) -> str:
    if name == "NIX_LDFLAGS":
        tokens = value.split()
        kept = []
        skip = False
        for i, t in enumerate(tokens):
            if skip:
                skip = False
                continue
            if t == "-rpath" and i + 1 < len(tokens) and not tokens[i + 1].startswith("/nix/store/"):
                skip = True
                continue
            kept.append(t)
        value = " ".join(kept)
    if name == "NIX_CFLAGS_COMPILE":
        value = re.sub(r"-frandom-seed=\S+", "-frandom-seed=bazel", value).strip()
        value = " ".join(value.split())
    if str(repo) in value or "outputs/out" in value:
        raise SystemExit(f"bazelrc_user: {name} still names a worktree path: {value}")
    if "," in value:
        # rules_rust's extra_rustc_env is a comma-separated list.
        raise SystemExit(f"bazelrc_user: {name} contains a comma, which extra_rustc_env can't carry")
    return value


def js_lines(path: str, state: Path) -> list[str]:
    """The JS side's settings (tooling/bazel-experiment/js/README.md).

    JS actions read only PATH from the action env, plus //bazel/js:extra_path,
    so these build settings don't touch any Rust action's key.
    """
    q = shlex.quote
    dirs = path.split(":")
    node = next((f"{d}/node" for d in dirs if os.access(f"{d}/node", os.X_OK)), None)
    if node is None:
        raise SystemExit("bazelrc_user: no node on the dev shell PATH")
    # Web scripts and their tests spawn git (tests that make a repository) and
    # hostname (scripts/dev-https.ts), which the dev shell doesn't carry: the
    # host's, resolved into /nix/store so every worktree writes the same value.
    extra = []
    for tool in ("git", "hostname"):
        found = shutil.which(tool)
        if found is None:
            raise SystemExit(f"bazelrc_user: no {tool} on PATH (web tests run it)")
        d = os.path.dirname(os.path.realpath(found))
        if d not in dirs and d not in extra:
            extra.append(d)
    lines = [
        # Bun's package cache for @npm's `bun install`, shared by every worktree.
        f"common --repo_env={q('BUN_INSTALL_CACHE_DIR=' + str(state / 'bun-cache'))}",
        # The dev shell's Node, as CI's web jobs run (bazel/js/node.bzl).
        f"common --repo_env={q('JS_NODE=' + os.path.realpath(node))}",
        f"build --//bazel/js:extra_path={q(':'.join(extra))}",
    ]
    if os.environ.get("BAZEL_EXPERIMENT_WASM_MACHINE_CACHE", "1") != "0":
        # wasm actions copy the entry with the package's key from the machine
        # cache `just run_local` fills (bazel/js/wasm_pack.mjs).
        cache = Path.home() / ".cache/macro-local/wasm-pkgs"
        lines.append(f"build --//bazel/js:wasm_machine_cache={q(str(cache))}")
    return lines


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", type=Path, required=True)
    ap.add_argument("--state", type=Path, required=True)
    args = ap.parse_args()
    repo, state = args.repo.resolve(), args.state.resolve()

    env = dev_env(repo, state)
    path = ":".join(p for p in env["PATH"].split(":") if p.startswith("/nix/store/"))
    passed = {"PATH": path}
    for name in PASS:
        if name in env:
            passed[name] = clean(name, env[name], repo)
    gcc = next(
        (f"{d}/gcc" for d in path.split(":") if "gcc-wrapper" in d and os.access(f"{d}/gcc", os.X_OK)),
        None,
    )
    if gcc is None:
        raise SystemExit("bazelrc_user: no gcc-wrapper on the dev shell PATH")

    q = shlex.quote
    lines = [
        "# Generated by tooling/bazel-experiment/bazelrc_user.py on every launcher run. Do not edit;",
        "# not checked in. Machine-specific paths and the Nix dev shell's toolchain environment.",
        f"startup --output_user_root={q(str(state / 'root'))}",
        f"common --disk_cache={q(str(state / 'disk-cache'))}",
        f"common --repository_cache={q(str(state / 'repo-cache'))}",
        # rules_cc's autoconfigured C toolchain: the dev shell's gcc wrapper.
        f"common --repo_env=CC={q(gcc)}",
    ]
    # Repository rules also need git (crate_universe's git sources), which the
    # dev shell doesn't carry: add the host's git, resolved into /nix/store.
    repo_env = dict(passed)
    if not any(os.access(f"{d}/git", os.X_OK) for d in path.split(":")):
        git = shutil.which("git")
        if git is None:
            raise SystemExit("bazelrc_user: no git on PATH (crate_universe fetches git crates)")
        repo_env["PATH"] = f"{path}:{os.path.dirname(os.path.realpath(git))}"
    for name, value in passed.items():
        lines.append(f"common --repo_env={q(name + '=' + repo_env[name])}")
        lines.append(f"common --action_env={q(name + '=' + value)}")
        lines.append(f"common --host_action_env={q(name + '=' + value)}")
    # Tests run with the PATH `cargo test` gets in the dev shell, plus the git
    # above (agent_git's tests run git and git-http-backend). Without it a test
    # sees Bazel's default /bin:/usr/bin, which on NixOS holds only sh.
    lines.append(f"test --test_env={q('PATH=' + repo_env['PATH'])}")
    rustc_env = ",".join(f"{k}={v}" for k, v in passed.items())
    lines.append(f"common --@rules_rust//rust/settings:extra_rustc_env={q(rustc_env)}")
    lines.append(f"common --@rules_rust//rust/settings:extra_exec_rustc_env={q(rustc_env)}")
    lines += js_lines(path, state)
    content = "\n".join(lines) + "\n"

    target = repo / ".bazelrc.user"
    if not target.exists() or target.read_text() != content:
        write_atomic(target, content)


if __name__ == "__main__":
    main()

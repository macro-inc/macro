#!/usr/bin/env python3
"""Regenerate one committed hex split on a refreshed reorg base.

Run inside the build slot and Nix shell:
  replay_hex_split.py <original-split-commit>

The current branch must contain the final split tooling, but not this split.
The original commit supplies the family path, normalization mode and fixups;
current source code supplies the regenerated split. This deliberately does
not cherry-pick source hunks. Review and commit with `git commit -C <commit>`.
"""
import argparse
from pathlib import Path
import subprocess
import sys
import tomllib


def git(*args):
    return subprocess.check_output(["git", *args], text=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("commit")
    args = parser.parse_args()
    commit = git("rev-parse", "--verify", args.commit + "^{commit}").strip()
    if git("status", "--porcelain").strip():
        raise SystemExit("replay requires a clean temporary worktree; preserve task edits")
    added = git("diff-tree", "--no-commit-id", "--name-only", "--no-renames", "-r", "--diff-filter=A", commit).splitlines()
    manifests = [path for path in added if path.startswith("crates/") and path.endswith("/core/Cargo.toml")]
    if len(manifests) != 1:
        raise SystemExit("expected one new core crate in the original split commit")
    core = tomllib.loads(git("show", f"{commit}:{manifests[0]}"))
    package = core["package"]["name"].removesuffix("_core")
    directory = manifests[0].removesuffix("/core/Cargo.toml")
    if Path(directory, "core").exists():
        raise SystemExit(f"{directory} is already split")
    removed = git("diff-tree", "--no-commit-id", "--name-only", "--no-renames", "-r", "--diff-filter=D", commit).splitlines()
    normalize = any(f"{directory}_{part}/Cargo.toml" in removed for part in ("inbound", "outbound"))
    settings_dir = Path(__file__).resolve().parent / "hex_splits"
    for suffix in ("toml", "patch"):
        relative = f"tooling/scripts/crate_moves/hex_splits/{package}.{suffix}"
        if git("ls-tree", "--name-only", commit, "--", relative).strip():
            settings_dir.mkdir(parents=True, exist_ok=True)
            # Preserve binary patch bytes exactly.
            content = subprocess.check_output(["git", "show", f"{commit}:{relative}"])
            (settings_dir / f"{package}.{suffix}").write_bytes(content)
        else:
            (settings_dir / f"{package}.{suffix}").unlink(missing_ok=True)
    command = [sys.executable, str(Path(__file__).with_name("split_hex_crate.py")), "--replay-settings"]
    if normalize:
        command.append("--normalize")
    subprocess.run(command + [directory], check=True)
    subprocess.run(["cargo", "x", "deps"], check=True)
    subprocess.run(["git", "add", "-u"], check=True)
    settings_path = "tooling/scripts/crate_moves/hex_splits"
    if settings_dir.exists() or git("ls-files", "--", settings_path).strip():
        subprocess.run(["git", "add", "-A", "--", settings_path], check=True)
    print(f"regenerated {package} from {commit}; inspect the diff and commit with git commit -C {commit}")


if __name__ == "__main__":
    main()

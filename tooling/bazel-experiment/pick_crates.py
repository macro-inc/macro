#!/usr/bin/env python3
"""Pick the crates the incremental-edit scenarios touch, from `cargo metadata`.

Prints, for workspace packages inside the local-stack build closure, how many
workspace packages depend on each one (directly and transitively), then the
picks written to results/crate-picks.json:

- core_by_count: the closure crate with the most transitive workspace
  dependents (ignoring the generated workspace-hack crate);
- leaf_candidates: local-stack service crates nothing else in the workspace
  depends on;
- chosen: the two files scenarios.py edits, with the reason (CHOSEN below).

Usage: cargo metadata --format-version 1 --offline > meta.json
       python3 tooling/bazel-experiment/pick_crates.py meta.json
"""

import json
import sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from stack import stack_bins  # noqa: E402

IGNORED = {"workspace-hack", "workspace_hack"}

# What scenarios.py edits, decided from this output (see BENCHMARKS.md).
CHOSEN = {
    "core": {
        "package": "macro_user_id",
        "file": "crates/macro_user_id/src/lib.rs",
        "why": "within 2% of the top crate's transitive dependents (262 vs cowlike's 268) "
        "but 186 direct ones against 12: the id crate every service touches, so edits to it "
        "are routine, while cowlike is a small helper it re-exports",
    },
    "leaf": {
        "package": "document_storage_service",
        "file": "services/document_storage_service/src/lib.rs",
        "why": "a local-stack service crate with no workspace dependents and the largest of "
        "them (~28k lines): the common edit, and a large crate shows the cost of rebuilding a "
        "whole crate (rules_rust is not incremental; cargo is)",
    },
}


def main() -> None:
    meta = json.loads(Path(sys.argv[1]).read_text())
    members = set(meta["workspace_members"])
    by_id = {p["id"]: p for p in meta["packages"]}
    name = {pid: by_id[pid]["name"] for pid in members}

    # Workspace-only dependency graph from the resolve (all dep kinds except
    # dev/build would need per-edge filtering; normal deps are what an edit
    # forces to rebuild for the binaries).
    deps = defaultdict(set)
    for node in meta["resolve"]["nodes"]:
        if node["id"] not in members:
            continue
        for d in node["deps"]:
            kinds = {k.get("kind") for k in d.get("dep_kinds", [])}
            if d["pkg"] in members and (None in kinds or "build" in kinds):
                deps[node["id"]].add(d["pkg"])

    rdeps = defaultdict(set)
    for a, bs in deps.items():
        for b in bs:
            rdeps[b].add(a)

    def closure(start, graph):
        seen, todo = set(), list(start)
        while todo:
            x = todo.pop()
            for y in graph.get(x, ()):
                if y not in seen:
                    seen.add(y)
                    todo.append(y)
        return seen

    bins = stack_bins()
    bin_pkgs = set()
    for pid in members:
        for t in by_id[pid]["targets"]:
            if "bin" in t["kind"] and t["name"] in {b for b, _ in bins}:
                bin_pkgs.add(pid)
    stack_closure = closure(bin_pkgs, deps) | bin_pkgs

    rows = []
    for pid in stack_closure:
        if name[pid] in IGNORED:
            continue
        trans = closure([pid], rdeps)
        rows.append(
            (
                len(trans),
                len(rdeps[pid]),
                len(trans & stack_closure),
                name[pid],
                by_id[pid]["manifest_path"],
            )
        )
    rows.sort(reverse=True)
    print(f"workspace members: {len(members)}; local-stack closure: {len(stack_closure)}")
    print("trans_rdeps direct_rdeps in_stack_closure package")
    for r in rows[:25]:
        print(f"{r[0]:11d} {r[1]:12d} {r[2]:16d} {r[3]}")

    core = rows[0]
    leaves = sorted(
        (r for r in rows if r[0] == 0 and any(pid for pid in bin_pkgs if name[pid] == r[3])),
        key=lambda r: r[3],
    )
    print("leaf candidates (stack service crates with no workspace dependents):")
    for r in leaves:
        print("   ", r[3])
    out = {
        "chosen": CHOSEN,
        "core_by_count": {"package": core[3], "trans_rdeps": core[0], "direct_rdeps": core[1],
                 "in_stack_closure": core[2]},
        "top_by_trans_rdeps": [
            {"package": r[3], "trans_rdeps": r[0], "direct_rdeps": r[1], "in_stack_closure": r[2]}
            for r in rows[:10]
        ],
        "leaf_candidates": [r[3] for r in leaves],
        "workspace_members": len(members),
        "stack_closure": len(stack_closure),
    }
    dest = HERE / "results" / "crate-picks.json"
    dest.parent.mkdir(exist_ok=True)
    dest.write_text(json.dumps(out, indent=2) + "\n")
    print(f"wrote {dest.relative_to(HERE.parents[1])}")


if __name__ == "__main__":
    main()

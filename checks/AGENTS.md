# checks

## What it is

Repository rules as loose Python scripts, one rule per file, run by `run.py`.
How to add one: [README.md](README.md).

| Rule | What it enforces |
| --- | --- |
| `service_dir_names.py` | Every directory under `services/` ends in `_service`. |
| `crate_layout.py` | Every package under `crates/` is at `crates/<group>/<name>` or `crates/<group>/<name>/{core,inbound,outbound}`; one client group, `crates/clients`. |
| `crate_hex_split.py` | Every crate family is split into `core/`, `inbound/` and `outbound/` behind a re-export-only facade, with dependencies pointing inward, or is in its `EXCLUSIONS` with a reason from `REASONS`. |

## Checks

- `just checks` (runs `checks/tests/` too)
- Prove a new rule fails on the mistake it guards against with a test in
  `checks/tests/` that builds a throwaway tree.

## Gotchas

- Standard library only: CI runs `python3` on a bare runner, with no Nix shell
  or packages.
- CI calls the Conventions workflow only when the paths in
  `tooling/xtask/crates/xtask_workflows/src/workflows/code_check_conventions.rs`
  (`PATHS`) change. A rule that reads files outside them adds those paths there,
  then runs `cargo x workflows`.
- Scripts run from the repository root; use relative paths. Python 3.11 or
  later (`tomllib`).
- The crate rules read the workspace from the root `Cargo.toml`: its `members`
  plus every path dependency they reach, which Cargo makes members too.
- To exclude a crate family from the hexagonal split, add
  `"crates/<group>/<name>": "<reason>"` to `EXCLUSIONS` in
  `crate_hex_split.py`. An entry that stops applying fails the check: remove
  it.

## Related

- Rules: `.agents/rules/checks.md` · Code rules: `rules/ast-grep/`

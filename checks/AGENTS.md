# checks

## What it is

Repository rules as Python scripts, one rule per file in `checks/python/`,
with their tests in `tests/`, all run by `run.py`. How to add one:
[README.md](README.md).

| Rule | What it enforces |
| --- | --- |
| [`service_dir_names.py`](checks/python/service_dir_names.py) | Every tracked directory directly under `services/` ends in `_service`; untracked leftovers are ignored. |
| [`crate_layout.py`](checks/python/crate_layout.py) | Workspace members under `crates/` follow the group and family layout, with one client group at `crates/clients`. Tracked Cargo directories, their ancestors and direct children of `crates/`, `services/` and `tooling/` use underscores. |
| [`crate_hex_split.py`](checks/python/crate_hex_split.py) | Crate families have a split with inward dependencies, direct layer feature use and operational CLIs, or record a reason in `EXCLUSIONS`. |

## Checks

- `just checks`
- Prove a new rule fails on the mistake it guards against with a test in
  `tests/` before committing.

## Gotchas

- Standard library only, Python 3.11 or newer: CI runs `python3` on a bare
  runner, with no Nix shell or packages.
- CI calls the Conventions workflow only when the paths in
  `tooling/xtask/crates/xtask_workflows/src/workflows/code_check_conventions.rs`
  (`PATHS`) change. A rule that reads files outside them adds those paths there,
  then runs `cargo x workflows`.
- Checks run from the repository root; use relative paths. Tests change into a
  temporary tree instead of reading the real one.
- The crate rules read workspace membership from the root `Cargo.toml`, including
  member globs and local path dependencies that join the workspace.
- The feature rule counts named Cargo feature requests in tracked Just recipes
  and `AGENTS.md` or `README.md` under crates, services and tooling. Use
  `-p <package>` for commands outside the package directory.
- Add an unsplit family or a split family missing a side to `EXCLUSIONS` in
  `crate_hex_split.py` with a reason from `REASONS`. Remove entries once they
  stop applying.
- `postmortem_for_fix.py` checks the pull request, not the tree: it reads
  `PR_TITLE`, `PR_NUMBER` and the file `PR_FILES_PATH` names, which only the PR Postmortem Check
  workflow sets (`pr_postmortem_check.rs`). It passes without `PR_TITLE`; a
  fix PR without `PR_FILES_PATH` fails.

## Related

- Rules: `.agents/rules/checks.md` · Code rules: `rules/ast-grep/`

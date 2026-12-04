# checks

## What it is

Repository rules as Python scripts, one rule per file in `checks/python/`,
with their tests in `tests/`, all run by `run.py`. How to add one:
[README.md](README.md).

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
- `postmortem_for_fix.py` checks the pull request, not the tree: it reads
  `PR_TITLE`, `PR_NUMBER` and `PR_FILES`, which only the PR Postmortem Check
  workflow sets (`pr_postmortem_check.rs`), and passes without them.

## Related

- Rules: `.agents/rules/checks.md` · Code rules: `rules/ast-grep/`

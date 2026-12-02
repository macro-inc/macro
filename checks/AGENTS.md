# checks

## What it is

Repository rules as loose Python scripts, one rule per file, run by `run.py`.
How to add one: [README.md](README.md).

## Checks

- `just checks`
- Prove a new rule fails on the mistake it guards against before committing.

## Gotchas

- Standard library only: CI runs `python3` on a bare runner, with no Nix shell
  or packages.
- CI calls the Conventions workflow only when the paths in
  `tooling/xtask/crates/xtask_workflows/src/workflows/code_check_conventions.rs`
  (`PATHS`) change. A rule that reads files outside them adds those paths there,
  then runs `cargo x workflows`.
- Scripts run from the repository root; use relative paths.

## Related

- Rules: `.agents/rules/checks.md` · Code rules: `rules/ast-grep/`

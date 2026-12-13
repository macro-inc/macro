# checks

Repository rules as Python scripts, one rule per file in `checks/python/`,
with their tests in `tests/`, all run by `run.py`. How to add one:
[README.md](README.md); when to add one: `.agents/rules/checks.md`.

## Checks

- `just checks`
- Prove a new rule fails on the mistake it guards against with a test in
  `tests/` before committing.

## Gotchas

- Standard library only, Python 3.11 or newer: CI runs `python3` on a bare
  runner, with no Nix shell or packages.
- Every `PR CI` run calls `run.py`, with no path filter, in the
  `repository checks` workflow (`code_check_repository.rs`), which `CI gate`
  waits for. Keep it fast: it is on every PR's critical path.
- Checks run in parallel from the repository root. Keep the checkout read-only
  and use relative paths. Run tests in a temporary tree.
- `postmortem_for_fix.py` checks the pull request, not the tree: it reads
  `PR_TITLE`, `PR_NUMBER` and `PR_BASE`, which the repository checks workflow
  sets, and passes without `PR_TITLE`. Its docstring shows how to run it on a
  branch by hand.
- `posthog_feature_flags.py` is the one check that reads the network: one
  PostHog request (plus one to Doppler for the key). Without a key it prints
  a `skipped:` line locally and fails in CI; the repository checks workflow
  passes it `DOPPLER_TOKEN`. It fails only on a declared key PostHog lacks;
  PostHog-only flags print as a `note:` and pass. Its tests swap both reads
  for fakes.
- `feature_flag_readers.py` finds flag readers with `git grep` over tracked
  files (Rust consts, web `key:` and `FlagKey` literals, outside tests); its
  `UNREAD` list only shrinks.
- `postmortem_files.py` validates every file under `postmortems/` with its own
  strict parser for the template's frontmatter subset; a new frontmatter key
  goes in its `REQUIRED` or `OPTIONAL` list.

## Related

- Rules: `.agents/rules/checks.md` · Code rules: `rules/ast-grep/`

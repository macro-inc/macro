# Repository checks

Repository rules that a short script can check: file layout, naming, the shape
of the tree. Code structure belongs in [`rules/ast-grep/`](../rules/ast-grep/).

Run them all with `just checks` (or `python3 checks/run.py`); `just check` runs
them too, and CI runs them on every pull request (`repository checks`, which
`CI gate` waits for).

## Layout

- `run.py`: runs every check, then the tests.
- `checks/python/<rule_name>.py`: one rule per file. Checks in another language
  get a sibling folder of `checks/python/`.
- `tests/`: unittest tests proving each check fails on the mistake it guards
  against.

## Add a rule

1. Add `checks/python/<rule_name>.py`, standard library only, runnable as
   `python3 checks/checks/python/<rule_name>.py` from the repository root.
2. Start it with a docstring: the rule and why it exists.
3. Print each finding as `path: message` and exit non-zero when there is one.
4. For a rule existing code breaks, allowlist the offenders in the script and
   fail on a stale entry too, so the list only shrinks
   ([`service_dir_names.py`](checks/python/service_dir_names.py) is the
   example).
5. Add `tests/test_<rule_name>.py` that builds a temporary tree and shows the
   rule fails on the mistake, and passes without it
   ([`test_service_dir_names.py`](tests/test_service_dir_names.py)).

`run.py` finds the new files by itself; there is nothing to register.
